//! SMV emitter for the queueless transition system. The paper's state
//! `σ = (x, y, s, t, a)` becomes nuXmv `VAR` ghost state and one SMV
//! transition is one application of one SOS rule — ContAssign, Always, NBA,
//! Time. [`encode`] wires that state together with `INIT` (`σ₀`,
//! [`emit_init`]), the micro-step relation (`emit_relation`) and the single
//! `INVARSPEC !a`.
//!
//! The one generalisation of the paper: values are words, not bits. `σ`'s `x`
//! is a dual-rail pair per variable — a `_val` word plus a `_kwn` known mask,
//! kwn bit 0 meaning x/z — and [`emit_expr`] lowers every expression to such a
//! pair. Rails are canonical only at the variable leaf, so callers must not
//! assume a state word read outside `emit_expr` is canonical, must widen a
//! `DualRail` to its target width before assigning, and must propagate
//! [`ExprError`] rather than unwrap it. Under [`XzMode::Split`] there is no
//! leaf mask and no canonicality at all: the pair spells four values,
//! `(val 1, kwn 0)` being `z`, and the masking obligation sits on the
//! operators. Reuse one [`ExprCtx`] per design and `.with_view(...)` to
//! re-point it at `$prev_*` or `next(...)`. Part-select assignment targets are
//! handled in `emit_trans`, not `emit_expr`.
//!
//! `σ`'s `y` is single-slot: one `(nba_val, nba_kwn, nba_pending)` triple per
//! variable, last-write-wins (see [`emit_variable_decls`]). `.` in dotted
//! sv2vs names becomes `$`; source names never contain `$`.
//!
//! # Where the encoder leaves the paper: the `EXT(...)` vocabulary
//!
//! The rest of the encoder cross-references the paper *positively* — rule
//! ContAssign, rule Always', `upd_v`, `<_σ`. A `// EXT(<name>):` marker is the
//! negative: it sits immediately above a branch, arm or field that exists for
//! something the paper's core does not have, so a reader who wants the core can
//! subtract mechanically instead of by judgement.
//!
//! The vocabulary is **closed** — these nine names and no others. The split
//! that matters is the anchor column: the first six are extensions the paper
//! *sanctions* and points at a passage that licenses them; the last three are
//! the tool going past the paper, and a reader reconciling tool against theory
//! should expect no passage to find.
//!
//! Seven of the nine now also *own a file*: `ext/<name>.rs` is where that
//! extension lives, and reading the paper's core means deleting `ext/`. A marker
//! surviving outside `ext/` therefore means something specific — that this
//! extension is woven into a rule rather than added on top of it — and each such
//! marker names the module that owns it. `ext/mod.rs` lists the two.
//!
//! | name | what it is | anchor | file |
//! |---|---|---|---|
//! | `EXT(atomic)` | `( atomic ... )` sets, rule Always' | paper ¶Bundled and Atomic Sets | `ext/atomic.rs` |
//! | `EXT(bundled)` | `( bundled ... )` sets, rule ContAssign' | paper ¶Bundled and Atomic Sets | `ext/bundled.rs` |
//! | `EXT(comb-start)` | `always_comb` time-zero restriction | paper ¶Combinational always before / LRM 9.2.2.2 | `ext/comb_start.rs` |
//! | `EXT(zero-delay)` | the `zero_delay` action | paper §Discussion, "Zero-delays" | `ext/zero_delay.rs` |
//! | `EXT(words)` | dual-rail words where the paper has scalar 𝔹 | paper ¶Expressions | `rails.rs`, `lower.rs` |
//! | `EXT(jump-to-deadline)` | `t' = min deadline` | paper ¶Time, the closing remark — the *printed* rule Time is `t + 1` | `ext/jump_to_deadline.rs` |
//! | `EXT(relative-time)` | deadlines as countdowns, no `t` at all | paper ¶Time, re-encoded — a bisimulation, since nothing observes absolute time | `ext/relative_time.rs` |
//! | `EXT(finish)` | `$finish` halting | **beyond the paper** | `ext/finish.rs` |
//! | `EXT(fuse)` | the quiescent NBA fold | **beyond the paper** — optimisation, no semantic content | `ext/fuse_nba.rs` |
//! | `EXT(xz-split)` | `z` as a distinct code point | **beyond the paper** (¶Expressions collapses `z` into `x`) | `rails.rs`, `lower.rs` |
//!
//! `EXT(words)` is marked once at module level in `rails.rs` and `lower.rs`,
//! whose every line is that extension; marking it per site there would drown
//! the signal. Per-site marking is for `flatten.rs` and the woven sites in
//! `rules.rs` and `model/`, where core and extension interleave.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write};
use std::rc::Rc;

use crate::ast::{
    BinaryOp, Bit, Block, Design, Edge, Expression, Label, NetKind, ProceduralKind, SiteId,
    Statement, UnaryOp, Value, Variable,
};

/// One emitted SMV line, appended to a `String`.
///
/// `impl Write for String` cannot fail, so the `Result` `writeln!` returns is
/// only ever discharged; spelling that as `let _ =` put four tokens of nothing
/// in front of every line of the encoder's output. Same arguments as
/// `writeln!`, and the same trailing newline.
///
/// `write!` survives at the three sites that deliberately append mid-line.
///
/// Declared above the `mod` list below, which is what puts it in scope for
/// every module of the encoder without an import.
macro_rules! emit {
    ($dst:expr, $($arg:tt)*) => {{
        let _ = writeln!($dst, $($arg)*);
    }};
}

mod analysis;
mod atomic;
mod constfold;
mod ext;
mod flatten;
mod lower;
mod model;
mod rails;
mod relation;
mod rules;
#[cfg(test)]
mod tests;

pub(crate) use analysis::*;
pub use atomic::*;
pub(crate) use constfold::*;
pub(crate) use flatten::*;
pub use lower::*;
pub(crate) use model::*;
pub use rails::*;
pub(crate) use relation::*;

/// Bit width of a declared/input variable.
pub(crate) fn word_width(v: &Variable) -> usize {
    match v {
        Variable::Scalar(_) => 1,
        Variable::Sized { size, .. } => (*size).max(1),
    }
}

/// The undotted source name of a variable.
pub(crate) fn base_name(v: &Variable) -> &str {
    match v {
        Variable::Scalar(name) => name,
        Variable::Sized { name, .. } => name,
    }
}

/// Mangle a dotted source name into an SMV-legal identifier.
fn mangle(name: &str) -> String {
    name.replace('.', "$")
}

/// Render a [`Label`] the way IR text and diagnostics spell it, e.g. `1.2`.
fn label_str(label: &Label) -> String {
    label
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

/// The `label` field shared by every [`Block`] variant.
fn block_label(block: &Block) -> &Label {
    match block {
        Block::Initial { label, .. }
        | Block::Procedural { label, .. }
        | Block::ContAssign { label, .. } => label,
    }
}

/// Per-variable dual-rail state plus the reified NBA slot `y(v)`: one
/// `(val, kwn, pending)` triple, so a second NBA to the same variable in the
/// same region overwrites the first.
fn emit_variable_decls(out: &mut String, name: &str, w: usize) {
    let m = mangle(name);
    // Current dual-rail value (the paper's `x`).
    emit!(out, "  {m}$val : unsigned word[{w}];");
    emit!(out, "  {m}$kwn : unsigned word[{w}];");
    // Previous-micro-step snapshot, kept for readable counterexample traces
    // and as `RailView::Prev`. Edge detection compares against the `$new_*`
    // defines within the same transition instead.
    emit!(out, "  {m}$prev_val : unsigned word[{w}];");
    emit!(out, "  {m}$prev_kwn : unsigned word[{w}];");
    // Reified NBA slot `y(v)`; `pending` is `v` in `dom(y)`.
    emit!(out, "  {m}$nba_val : unsigned word[{w}];");
    emit!(out, "  {m}$nba_kwn : unsigned word[{w}];");
    emit!(out, "  {m}$nba_pending : boolean;");
}

/// Emit the whole `MODULE main`: the `VAR` ghost state, `INIT` (`σ₀`),
/// the micro-step transition relation, and the single `INVARSPEC !a`. Fails
/// for a design the encoder cannot represent faithfully rather than emitting
/// approximate SMV.
pub fn encode(design: &Design) -> Result<String, EncodeError> {
    encode_opts(design, EncodeOptions::default())
}

/// [`encode`] at a chosen [`EncodeOptions`].
///
/// Every field but `divisors` is a deliberate choice by whoever is encoding.
/// `divisors` is not: only the fallback path in [`check_ir_opts`], after nuXmv
/// has refused a model, asks for anything but the default.
///
/// [`check_ir_opts`]: crate::nuxmv::check_ir_opts
pub fn encode_opts(design: &Design, opts: EncodeOptions) -> Result<String, EncodeError> {
    let mut spec = emit_invarspec(design);
    spec.push_str(&emit_ltlspec(design));
    emit_module(design, Spec::Verbatim(&spec), opts)
}

/// Everything an encoding is parameterised by that is not in the IR. The
/// default is the configuration the paper and the case study are written
/// against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EncodeOptions {
    /// Which instantiation of `<_σ` the eligibility `INVAR` carries.
    pub order: SchedOrder,
    /// How a `/` divisor is kept non-zero; chosen by retry, not prediction.
    pub divisors: DivisorEncoding,
    // EXT(jump-to-deadline): the non-default arm only.
    /// How rule Time advances `t`.
    pub time: TimeRule,
    // EXT(fuse)
    /// Whether a step that quiesces the design absorbs the NBA commit that
    /// can only follow it.
    pub fuse: Fusion,
    // EXT(comb-start): the non-default arm only.
    /// When an `always_comb` may take its time-zero trigger.
    pub comb_start: CombStart,
    // EXT(xz-split): the non-default arm only.
    /// Whether the rails spell `z` apart from `x`.
    pub xz: XzMode,
}

/// When an `always_comb` may take its time-zero trigger. Orthogonal to
/// [`SchedOrder`]: this restricts which processes may go first, `<_σ` the
/// order within whatever may go.
/// [`Model::emit_priority_order`](crate::encode::model) groups `always_comb`
/// actions after the rest so the two cannot leave a state with no successor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CombStart {
    /// No constraint: an `always_comb` is eligible as soon as it is ready.
    #[default]
    Free,
    // EXT(comb-start)
    /// IEEE 1800-2023 clause 9.2.2.2. *Started* is a monotone ghost
    /// `p{i}$started` per procedural process, set the first time the scheduler
    /// picks it; continuous assignments are not counted.
    AfterProceduresStarted,
}

/// Whether the transition relation keeps the micro-step in which rule NBA is
/// the only eligible action as a state of its own. Gated on a step that
/// writes no declared variable, so the existing `$chg` and `trigger` defines
/// are already the composed transition's. Off by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fusion {
    /// Every rule application is a state of its own.
    #[default]
    Off,
    // EXT(fuse)
    /// A `sched = p_i` / `sched = b_j` step that writes no variable and leaves
    /// rule NBA as the only eligible action commits `y` in the same
    /// transition.
    Quiescent,
}

/// How rule Time advances `t`. Neither answer weakens a `HOLDS`. Only a
/// process that can park is folded over, see [`Model::emit_time_advance`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimeRule {
    /// `t' = t + 1`, stuttering at the design's time bound. The default.
    #[default]
    Increment,
    // EXT(jump-to-deadline)
    /// `t' = min{d : status(p) = delay_{i,d}}`, self-looping when nothing is
    /// delayed — so a design with no `delay` reports `time advanced=no`. Still
    /// saturating: a deadline past the design's time bound is not a candidate,
    /// so `t` stops at the bound and a process parked past it stays parked.
    JumpToDeadline,
    // EXT(relative-time)
    /// No absolute clock at all: a deadline is a *countdown*, rule Delay writes
    /// `d` where the other two write `t + d`, and rule Time decrements every
    /// pending countdown by the smallest of them.
    ///
    /// The one answer of the three with **no horizon**: `t` is what saturates,
    /// so deleting it deletes the truncation. Nothing observes absolute time —
    /// `sv2vs` refuses `$time` in expression position and the only reader of
    /// `t` is the scheduler's own `p$deadline = t` — so `σ ↦ (p$deadline − t)ₚ`
    /// is a bisimulation and this is a re-encoding, not a second semantics.
    ///
    /// Subsumes [`JumpToDeadline`](Self::JumpToDeadline): advancing by the
    /// minimum *is* the jump, exact rather than optional.
    Relative,
}

impl TimeRule {
    /// Whether the model carries an absolute clock `t`. Everything sized by,
    /// compared against or initialised from `t` asks this rather than matching
    /// the variant, so a fourth answer cannot silently miss a site.
    pub(crate) fn has_absolute_clock(self) -> bool {
        !matches!(self, TimeRule::Relative)
    }
}

/// Which instantiation of `<_σ` an encoding carries. Restricting the
/// scheduler only removes schedules: a `VIOLATED` under [`SchedOrder::Source`]
/// is still a real counterexample, but a `HOLDS` proves the property for that
/// one scheduler only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SchedOrder {
    /// `<_σ = {}`.
    #[default]
    Free,
    /// The source-order instantiation. Process index *is* source order:
    /// `sv2vs` labels blocks with a monotone counter as it walks the
    /// elaborated design, and an instance's blocks land at the instantiation
    /// site.
    Source,
}

/// The whole `MODULE main` for `design`, ending in `spec`: the only thing
/// [`encode`] and [`encode_probe`] differ by. Same VAR / INIT / relation
/// verbatim, `opts` included, so a probe is a query about exactly the
/// transition system the verdict was computed over.
fn emit_module(
    design: &Design,
    spec: Spec<'_>,
    opts: EncodeOptions,
) -> Result<String, EncodeError> {
    let model = Model::build_with(design, opts)?;
    let spec = match spec {
        Spec::Verbatim(s) => s.to_string(),
        Spec::Probe(p) => p.invarspec(&model),
    };
    let mut out = model.emit_var();
    out.push_str(&model.emit_init());
    out.push_str(&model.emit_relation()?);
    // Last: the operand bindings the sections above refer to by name. A
    // `DEFINE` is an equation, so a section after its uses is fine.
    out.push_str(&model.cur.shared_defines());
    out.push_str(&model.cur.opaque_divisors());
    out.push_str(&spec);
    Ok(out)
}

/// What [`emit_module`] ends the module with. A [`Probe`] cannot be rendered
/// before the model exists (see [`Probe::invarspec`]), so it is written once
/// the model is in hand.
enum Spec<'s> {
    Verbatim(&'s str),
    Probe(Probe),
}

/// A progress/vacuity probe: a bounded query whose counterexample is the good
/// news. `INVARSPEC !a` holding to bound `k` also holds for a dead transition
/// relation, so a probe asks for an invariant a healthy model violates.
///
/// Checked in its own nuXmv run with `probe` as the model's only property, or
/// [`crate::nuxmv::parse_verdict`]'s single verdict would be ambiguous.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Probe {
    /// `INVARSPEC !seen`, falsified iff some `assert(e)` was actually
    /// evaluated within the bound, whether it passed or failed. The primary
    /// non-vacuity signal: an assertion that is never reached cannot fail, so
    /// `!a` holds for free.
    AssertReached,
    /// `INVARSPEC t = 0`, falsified iff simulation time advanced. Secondary
    /// colour only; never promote it into the health check. A dead model
    /// advances `t` immediately too, and a `no` usually just means `k` is too
    /// small. With `clk` a free input a posedge costs no time step, so `t`
    /// measures settling, not clock cycles.
    TimeAdvanced,
}

impl Probe {
    /// The probe's `INVARSPEC`, whose falsification is the positive answer.
    /// Takes the model because `t` is a word: its zero has to be written at
    /// the model's own [`Model::time_width`].
    fn invarspec(self, model: &Model) -> String {
        match self {
            Probe::AssertReached => "INVARSPEC !seen;\n".to_string(),
            // EXT(relative-time): no clock to read, so the same question is
            // asked of the monotone ghost rule Time raises.
            Probe::TimeAdvanced if !model.time.has_absolute_clock() => {
                "INVARSPEC !t$moved;\n".to_string()
            }
            Probe::TimeAdvanced => format!("INVARSPEC t = {};\n", model.time_const(0)),
        }
    }
}

/// The bound the encoder puts on `t` for `design`: [`TIME_BOUND`] raised to
/// the longest delay chain any one process can schedule.
///
/// Public because an unbounded IC3 proof is a proof over states with `t <= `
/// this and no further, so the verdict has to print it.
pub fn time_bound(design: &Design, opts: EncodeOptions) -> Result<usize, EncodeError> {
    Ok(Model::build_with(design, opts)?.time_bound)
}

/// Emit `design`'s module carrying `probe` as its only property. See [`Probe`].
pub fn encode_probe(design: &Design, probe: Probe) -> Result<String, EncodeError> {
    encode_probe_opts(design, probe, EncodeOptions::default())
}

/// [`encode_probe`] at a chosen [`EncodeOptions`]. Must match the verdict
/// run's in every field, including which `t` values have states — a probe
/// encoded at different options is evidence about a different transition
/// system.
pub fn encode_probe_opts(
    design: &Design,
    probe: Probe,
    opts: EncodeOptions,
) -> Result<String, EncodeError> {
    emit_module(design, Spec::Probe(probe), opts)
}

// EXT(words) — this whole section. The paper's `e` evaluates to a scalar 𝔹;
// everything below is the word-level generalisation ¶Expressions sanctions but
// does not carry out, so no line of it subtracts to something the paper prints.
// EXT(xz-split) is called out per site within it.
//
// Dual-rail expression lowering
//
// [`DualRail`] carries the result width; [`ExprCtx`] the widths of the
// leaves, since SMV word operators require equal-width operands. The x-rule
// per operator class is `notes-x-propagation.md`, which is normative.
//
// Canonical rails (invariant maintained here, relied on by `===`): a `val`
// bit is 0 wherever its `kwn` bit is 0. Established at the leaf: reading
// variable `v` emits `(v$val & v$kwn)`, never a bare `v$val`, so `emit_trans`
// need not constrain state words to be canonical, and two x bits always
// compare equal under `===`. EXT(xz-split): [`XzMode::Split`] drops the leaf mask and reads
// the fourth code point as `z`, so `===` answers Table 11-11 with no change
// to its lowering, and every operator whose answer under an unknown operand
// is `x` masks on the way out ([`Lowered::x_canon`]).
//
// Signedness: the IR carries no signedness on variables, so all variables and
// derived expressions are unsigned (widening a non-constant zero-extends). A
// `Value::BV` literal's `signed` flag is honoured by rebuilding the bit vector
// on widening, never via SMV `signed()`/`extend()`. `$signed(e)` on a
// non-constant returns [`ExprError::Unsupported`]; `$unsigned(e)` is the
// identity.
//
// Width and conversion per operator class:
//
// | class | operands widened to | result width |
// |---|---|---|
// | arithmetic `+ - * / %`, unary `-` | `max(lw, rw)` | that same width |
// | bitwise `& | ^`, unary `~` | `max(lw, rw)` | that same width |
// | relational, `==`/`!=`, `===`/`!==` | `max(lw, rw)` | 1 |
// | logical `&& || !`, reductions `u& u| u^` | not widened (self-determined) | 1 |
// | shifts `<< >>` | left kept, amount used as-is | left width |
// | `concat` | not widened | sum of operand widths |
// | `select` (constant bounds) | n/a | `max-min+1` |
// | `?:` | arms widened to `max` | that same width |
//
// A bare `Value::Number` (unsized IR number, e.g. a delay amount or select
// bound) is a fully-known constant of `INT_WIDTH` bits, or wider if it
// doesn't fit; Verilog's unsized-integer width.

/// Emit the `INIT` constraint, `σ₀`. What it adds beyond `σ₀`: `prev_* = *`,
/// so no spurious edge is visible out of the initial state. And since an
/// `always_comb`'s derived event control sits at the *end* of its body (see
/// [`Model::build`]), starting every process ready at pc `1` runs a comb body
/// once at time 0 where an `always_ff` parks on its event control first.
pub fn emit_init(design: &Design) -> String {
    match Model::build(design) {
        Ok(m) => m.emit_init(),
        // Only reachable for a design `encode` would reject anyway. No model
        // means no `max_delay`, so `t`'s word is written at the width a
        // design with no delay chain would get.
        Err(_) => format!(
            "INIT\n  t = 0ud{}_0 &\n  a = FALSE &\n  seen = FALSE;\n",
            time_word_width(TIME_BOUND)
        ),
    }
}

/// Emit the micro-step transition relation. See the note below for the
/// `sched` scheduler-choice mechanism and the `VAR`/`DEFINE`/`INVAR`/`ASSIGN`
/// shape. Also where `a` evolves: monotone, `next(a) = a | (some assert(e)
/// fired with e false)`, one property for the whole design.
pub fn emit_trans(design: &Design) -> Result<String, EncodeError> {
    Model::build(design)?.emit_relation()
}

/// The design's single safety property, `INVARSPEC !a`. The driver in
/// [`crate::nuxmv`] checks it with `msat_check_invar_bmc -a falsification`;
/// general LTL safety properties are emitted separately via [`emit_ltlspec`].
pub fn emit_invarspec(_design: &Design) -> String {
    "INVARSPEC !a;\n".to_string()
}

/// Seam for future general LTL safety properties (`LTLSPEC ...`). Empty today:
/// the driver in [`crate::nuxmv`] already issues `msat_check_ltlspec_bmc`, so
/// anything emitted here is checked without further wiring.
pub fn emit_ltlspec(_design: &Design) -> String {
    String::new()
}

// The micro-step transition relation
//
// Where it lives: `rules.rs` is one function per printed rule, `ext/` one
// module per `EXT(...)` name, `relation.rs` the slots they contribute to and
// the renderer that turns those into the sections below, and
// `Model::emit_relation` the driver that calls them in the paper's order.
//
// The scheduler-choice indicator `i` is transliterated
// literally: a free
//
//     VAR sched : { p0, ..., p{n-1}, nba, zero_delay, time };
//
// picks which SOS rule fires, an `INVAR` restricts `sched` to the rules whose
// premises hold, and every next-state variable is a single deterministic
// `ASSIGN next(x) := case ... esac` keyed on `sched`.
//
// | `sched` | rule | premise |
// |---|---|---|
// | `p_i` | ContAssign / Always | `s(p_i) = ready` |
// | `nba` | NBA | nothing ready, `y` non-empty, no 0-delay pending |
// | `zero_delay` | `#0` | nothing ready, some `delay_{i,d}` with `d = t` |  EXT(zero-delay)
// | `time` | Time | nothing ready, `y` empty, no 0-delay pending |
//
// EXT(zero-delay): the `zero_delay` row is the whole of that extension in this
// table — it is the added rule §Discussion asks for, and the "no 0-delay
// pending" conjunct in the `nba` and `time` rows is the premise the same
// passage adds to those two rules.
//
// Some action is always eligible, so the relation is total and BMC never sees
// a deadlock state.
//
// The post-state of every variable is named once as `v$new_val`/`v$new_kwn`,
// a `DEFINE` over the current state and `sched`, and `next(v$val) :=
// v$new_val` publishes it. `trigger(ee, σ, σ')` needs both sides of
// the same transition and nuXmv's `ASSIGN` may not read another variable's
// `next`. `RailView::New` points [`emit_expr`] at those defines.
//
// Program-counter model: each procedural body is flattened once into a
// straight-line, 1-indexed instruction list ([`Instr`]), so `step_{l,i}`
// becomes a `case` over a finite `p$pc`. An `always_comb` has no `ee` in the
// IR, so one is synthesised, level-sensitive on every name the body reads and
// placed at the end of the body.
//
// EXT(atomic): an `( atomic ... )` set is a composed transition, not a
// constraint on `sched` — a `DEFINE` graph adding no ghost state. EXT(bundled):
// a `( bundled ... )` set is one `sched` value for the whole set and none for
// its members. Both in full in `ext/atomic.rs` and `ext/bundled.rs`.
//
// No fairness constraint is emitted: `INVARSPEC !a` is a safety property, and
// starving a process can only omit counterexamples, never invent one.
//
// Time: `t' = t + 1`, `t` a word sized for `N`; the `time` action stutters at
// the bound rather than deadlocking, because `N` lives in `t$new`'s guard and
// not in the type. `N` is [`TIME_BOUND`] raised to the longest delay chain the
// design can schedule.
//
// Departures from the paper: `upd_v`'s wake side-effect skips an `Always`
// process that fired this micro-step (its status is whatever `step_{l,i}`
// produced); `if` under x takes the known-true branch only; statement-position
// `( call ... )` (`$display`, `$finish`, ...) is a `noop`, since the IR has no
// side-effect model for them.

/// Floor for the simulation clock `t`; the `time` action stutters at the
/// bound instead of deadlocking. The bound actually emitted is per design —
/// this floor raised to the longest delay chain any one process can schedule,
/// so a stimulus that runs past the floor is not cut short. Widening is
/// close to free only because `t` is a word, see [`Model::time_width`].
pub const TIME_BOUND: usize = 32;

/// Bits needed to carry every value of `t` and `p$deadline`, the largest of
/// which is `top`; see [`Model::time_width`], which is the caller that knows
/// what `top` is.
pub(crate) fn time_word_width(top: usize) -> usize {
    (usize::BITS - top.leading_zeros()).max(1) as usize
}

/// Why a design could not be encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    /// An expression [`emit_expr`] declines to lower.
    Expr(ExprError),
    /// A statement-level construct with no faithful micro-step encoding.
    Unsupported(String),
    /// A design the encoder declines on size rather than on faithfulness: the
    /// model is well within the semantics, it is just bigger than this
    /// encoder will build. Kept apart from [`Unsupported`](Self::Unsupported)
    /// so that translator coverage keeps counting one thing.
    TooLarge(String),
}

impl From<ExprError> for EncodeError {
    fn from(e: ExprError) -> Self {
        EncodeError::Expr(e)
    }
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EncodeError::Expr(e) => write!(f, "{e}"),
            EncodeError::Unsupported(what) => write!(f, "unsupported in emit_trans: {what}"),
            EncodeError::TooLarge(what) => write!(f, "too large to encode: {what}"),
        }
    }
}

impl std::error::Error for EncodeError {}
