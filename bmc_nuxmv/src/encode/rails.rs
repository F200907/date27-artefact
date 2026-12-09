//! Dual-rail values, the expression context, staged writes and shared
//! `DEFINE` interning: the vocabulary expression lowering emits into.
//!
//! EXT(words) — the whole module. The paper's expressions evaluate to a scalar
//! 𝔹 and ¶Expressions defers word-level operators to bit-blasting; a
//! [`DualRail`] is that generalisation carried out directly, so nothing here
//! subtracts to a line the paper prints. The `EXT(...)` vocabulary is closed in
//! [`super`]; only EXT(xz-split) is marked per site below, since [`XzMode`] is
//! the one axis on which this module goes past the paper rather than around it.

use super::*;

/// Width of an unsized IR `Value::Number` in expression position (Verilog's
/// unsized-integer width).
pub(crate) const INT_WIDTH: usize = 32;

/// Width of the `$random` ghost input (Verilog `$random` returns a 32-bit int).
pub(crate) const RANDOM_WIDTH: usize = 32;

// EXT(xz-split): the type, and every `is_split()` branch reachable from it.
/// Whether the two rails spell three values or four.
///
/// The rail pair has four code points, so the distinction costs no extra
/// state. What it costs instead is the canonical-rails invariant, which
/// exists to make `(val = 1, kwn = 0)` unreachable: dropping it moves the
/// masking obligation off the leaf (one mask, once) and onto every operator
/// that answers `x` under an unknown operand, see
/// [`Lowered::x_canon`](super::Lowered::x_canon).
///
/// | `(val, kwn)` | [`Merged`](XzMode::Merged) | [`Split`](XzMode::Split) |
/// |---|---|---|
/// | `(0, 1)` | `0` | `0` |
/// | `(1, 1)` | `1` | `1` |
/// | `(0, 0)` | `x` (and `z`) | `x` |
/// | `(1, 0)` | unreachable | `z` |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum XzMode {
    /// `x` and `z` are one value, as the paper has them. The default. Rails
    /// are canonical: a `val` bit is 0 wherever its `kwn` bit is 0.
    ///
    /// Lossless for every operator except `===`/`!==` and the `case` defined
    /// by them; `notes-x-propagation.md` states that defect and its corpus
    /// witness.
    #[default]
    Merged,
    /// `z` is its own value, spelled by the code point canonicality forbids,
    /// so `===`/`!==` — the one pair that reads `kwn` as data — answer their
    /// own table exactly.
    Split,
}

impl XzMode {
    pub(crate) fn is_split(self) -> bool {
        matches!(self, XzMode::Split)
    }
}

/// A lowered expression: the dual-rail pair of SMV expression strings, both
/// `width` bits wide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DualRail {
    pub val: String,
    pub kwn: String,
    /// Bit width of both rails; SMV word operators require equal widths.
    pub width: usize,
    /// How the pair spells an unknown bit. Needed by every reader that treats
    /// the `val` rail as a number rather than as bits, since under
    /// [`XzMode::Split`] a set value bit at an unknown position is a `z` and
    /// not a 1.
    pub xz: XzMode,
}

impl DualRail {
    pub fn new(val: impl Into<String>, kwn: impl Into<String>, width: usize) -> Self {
        Self {
            val: val.into(),
            kwn: kwn.into(),
            width,
            xz: XzMode::Merged,
        }
    }

    /// The same pair read under `xz`. Set once, where a [`Lowered`](super::Lowered)
    /// becomes a `DualRail`, and carried by every derived rail from there.
    pub(crate) fn with_xz(mut self, xz: XzMode) -> Self {
        self.xz = xz;
        self
    }

    /// Boolean: the rail's Verilog truth value is known true, some bit being a
    /// known 1. Under [`XzMode::Split`] the mask is load-bearing: a `z` bit
    /// carries value 1 and is not a truth value.
    pub fn is_true(&self) -> String {
        // EXT(xz-split)
        let val = if self.xz.is_split() {
            format!("({} & {})", self.val, self.kwn)
        } else {
            self.val.clone()
        };
        format!("({} != {})", val, zeros(self.width))
    }

    /// Zero/ones-extend or truncate to exactly `w` bits (Verilog's
    /// assignment-context width coercion).
    pub(crate) fn fit(&self, w: usize) -> DualRail {
        match self.width.cmp(&w) {
            std::cmp::Ordering::Equal => self.clone(),
            std::cmp::Ordering::Less => {
                let k = w - self.width;
                let (val, kwn) = zero_extend_pair(&self.val, &self.kwn, k);
                DualRail::new(val, kwn, w).with_xz(self.xz)
            }
            std::cmp::Ordering::Greater => {
                // `w` comes from the IR (e.g. `Model::target_width`'s sum over
                // a `concat` target); an empty concat would make `w == 0` and
                // underflow `w - 1`, so guard rather than trust every caller.
                debug_assert!(w > 0, "DualRail::fit to width 0");
                let hi = w.saturating_sub(1);
                DualRail::new(
                    format!("{}[{hi}:0]", paren(&self.val)),
                    format!("{}[{hi}:0]", paren(&self.kwn)),
                    w,
                )
                .with_xz(self.xz)
            }
        }
    }

    /// The `[hi:lo]` slice of both rails.
    pub(crate) fn slice(&self, hi: usize, lo: usize) -> DualRail {
        DualRail::new(
            format!("{}[{hi}:{lo}]", paren(&self.val)),
            format!("{}[{hi}:{lo}]", paren(&self.kwn)),
            hi - lo + 1,
        )
        .with_xz(self.xz)
    }
}

/// Why an expression could not be lowered, rather than emitting an
/// approximate encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprError {
    /// A name with no entry in `( declared … )` / `( inputs … )`, so its width
    /// is unknown and no word can be typed.
    UnknownVariable(String),
    /// A construct with no faithful dual-rail word encoding yet.
    Unsupported(String),
}

impl fmt::Display for ExprError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExprError::UnknownVariable(n) => {
                write!(f, "no declared width for variable `{n}`")
            }
            ExprError::Unsupported(what) => write!(f, "unsupported in emit_expr: {what}"),
        }
    }
}

impl std::error::Error for ExprError {}

/// Which copy of the dual-rail state an expression reads.
///
/// `emit_trans` needs all three: the guard of a micro-step reads [`Current`],
/// the `trigger(ee, σ, σ')` edge predicate reads the [`Prev`] snapshots, and a
/// right-hand side constrained against the post-state reads [`Next`].
///
/// [`Current`]: RailView::Current
/// [`Prev`]: RailView::Prev
/// [`Next`]: RailView::Next
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RailView {
    /// `v$val` / `v$kwn`.
    #[default]
    Current,
    /// `v$prev_val` / `v$prev_kwn`: the previous-step snapshot.
    Prev,
    /// `next(v$val)` / `next(v$kwn)`.
    Next,
    /// `v$new_val` / `v$new_kwn`: the post-micro-step value as a `DEFINE` over
    /// the current state, which is what [`emit_trans`] uses for the
    /// `trigger(ee, σ, σ')` predicate. It is not `next(...)`: an SMV `ASSIGN
    /// next(x) := ...` may not read another variable's `next`, so the
    /// post-state is named once as a define and consumed from there.
    New,
    /// The value of `v` partway through a composed atomic run, as a DEFINE
    /// over the run's earlier positions.
    ///
    /// Which name that is depends on the name and on where in the run the
    /// read happens, so the routing lives in [`StagedDefs`] rather than in
    /// this variant: a name the run has not written yet resolves to the base
    /// rail, one written at position `w` to `p{proc}$q{w}$...`, and one two
    /// in-run paths disagree about to the phi at the merge, `p{proc}$m{k}$...`.
    /// `at` is the position being lowered, used only when no environment is
    /// supplied (see [`view_prefix`]).
    Staged { proc: usize, at: usize },
}

/// Which of a variable's five rails a name is being resolved for. The two
/// halves of a run's written set are tracked apart, so a variable the run only
/// queues stages its `$nba_*` rails and still reads `$val` from the state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Rail {
    /// `$val` / `$kwn`: what a blocking assignment writes.
    Val,
    /// `$nba_val` / `$nba_kwn` / `$nba_pending`: what a queued one writes.
    Nba,
}

impl Rail {
    /// The name suffixes this half carries. One definition names them all, so
    /// a read of any of them resolves through the same prefix.
    pub(crate) fn suffixes(self) -> &'static [&'static str] {
        match self {
            Rail::Val => &["val", "kwn"],
            Rail::Nba => &["nba_val", "nba_kwn", "nba_pending"],
        }
    }
}

/// The guard on each in-run edge, by `(from, to)` dense index: the condition
/// `step*_{l,A}` continues into the successor under. Computed once, at the
/// predecessor, and read by both `live` and the phi arms.
pub(crate) type EdgeGuards = BTreeMap<(usize, usize), String>;

/// The names one process's composed atomic runs can write, split the way the
/// rails are.
///
/// A stage emits a rail only for a name in the matching half, and a read of
/// any other name resolves to the base name instead of a staged one: the run
/// never touches it, so stage 0 and stage `N` hold the same value and the
/// rails between them would be pure identity.
///
/// Both sets hold mangled names, the form the rails are named in, so the
/// membership test on an expression leaf never has to re-mangle.
#[derive(Debug, Default)]
pub struct StagedWrites {
    pub(crate) imm: BTreeSet<String>,
    pub(crate) queued: BTreeSet<String>,
}

impl StagedWrites {
    /// Does the run write the `rail` half of `m` (already mangled)?
    pub(crate) fn writes(&self, rail: Rail, m: &str) -> bool {
        match rail {
            Rail::Val => self.imm.contains(m),
            Rail::Nba => self.queued.contains(m),
        }
    }

    /// Rails the composed transition delivers a merged result for: two for an
    /// immediate target, three for a queued one. The width
    /// [`atomic_chain_cost`] multiplies the exit count by.
    pub(crate) fn rails_per_stage(&self) -> usize {
        2 * self.imm.len() + 3 * self.queued.len()
    }
}

/// The reaching definition of every name the composed run has written, at the
/// position an expression is currently being lowered at.
///
/// A stack per name per rail half, pushed as
/// [`emit_atomic_chain`](Model::emit_atomic_chain) walks the dominator tree of
/// the in-run DAG and popped as it leaves a subtree: textbook SSA renaming.
/// A name with an empty stack has no definition reaching here, so it resolves
/// to the base rail: the run has not touched it, and the state's own value is
/// the right one.
///
/// This is the half that can change a verdict silently. Resolve a read to a
/// definition the taken path did not make and the model still checks, still
/// terminates, and answers about a different design. No `HOLDS` catches that,
/// which is why the tests around it are stated as pairs
/// (`a_read_of_a_written_variable_names_the_position_that_wrote_it` against
/// `a_read_of_an_unwritten_variable_names_the_base_rail`) and why the
/// artefact case study's counterexample lengths are a second net.
#[derive(Debug, Default)]
pub(crate) struct StagedDefs {
    pub(crate) imm: RefCell<BTreeMap<String, Vec<String>>>,
    pub(crate) queued: RefCell<BTreeMap<String, Vec<String>>>,
}

impl StagedDefs {
    pub(crate) fn half(&self, rail: Rail) -> &RefCell<BTreeMap<String, Vec<String>>> {
        match rail {
            Rail::Val => &self.imm,
            Rail::Nba => &self.queued,
        }
    }

    /// The naming prefix a read of `m` (already mangled) resolves to, or
    /// `None` for "nothing in this run has written it".
    pub(crate) fn prefix(&self, rail: Rail, m: &str) -> Option<String> {
        self.half(rail)
            .borrow()
            .get(m)
            .and_then(|s| s.last().cloned())
    }

    pub(crate) fn push(&self, rail: Rail, m: &str, prefix: String) {
        self.half(rail)
            .borrow_mut()
            .entry(m.to_string())
            .or_default()
            .push(prefix);
    }

    pub(crate) fn pop(&self, rail: Rail, m: &str) {
        if let Some(stack) = self.half(rail).borrow_mut().get_mut(m) {
            stack.pop();
        }
    }

    /// Every name with a definition reaching here, and the prefix it resolves
    /// to: what the exit merge and a phi operand need to read off.
    pub(crate) fn live(&self, rail: Rail) -> Vec<(String, String)> {
        self.half(rail)
            .borrow()
            .iter()
            .filter_map(|(m, s)| s.last().map(|p| (m.clone(), p.clone())))
            .collect()
    }
}

/// An operand rail longer than this is bound to a `DEFINE` and referred to by
/// name (see [`SharedDefines`]). Below it, inlining is cheaper to read and to
/// diff: a leaf rail is ~25 characters and a single operator over two leaves
/// well under the bound, so ordinary one-level expressions emit exactly the
/// text they always did.
pub(crate) const SHARE_ABOVE: usize = 160;

/// Operand rails bound to their own `DEFINE`, so a lowering that names an
/// operand twice pays for that operand's text once.
///
/// Without it the encoder is O(2^n) in nesting depth: [`lower_conditional`]
/// writes each arm into both a `case` arm and the merge term, and the bitwise
/// operators write each operand's `kwn` into two of the three absorbing
/// clauses, so a right-nested chain doubles the emitted text per level. A
/// depth-30 `?` chain, what a parameter-selecting table lowers to, then
/// exhausts memory before nuXmv is ever spawned. Naming an operand once caps
/// what one level can add, which makes sizing linear.
///
/// One pool per [`ExprCtx`] and its [`with_view`](ExprCtx::with_view) clones,
/// so every view of a design feeds the one section `emit_module` drains.
#[derive(Debug, Default)]
pub(crate) struct SharedDefines {
    pub(crate) bound: RefCell<Vec<String>>,
    /// Body -> its index in `bound`, so an identical rail is named once.
    pub(crate) index: RefCell<BTreeMap<String, usize>>,
    /// Name prefix, chosen against the design's own names ([`fresh_prefix`]).
    pub(crate) prefix: String,
}

/// A `$`-separated prefix no mangled source name can start with. Source names
/// never contain `$`, but `mangle` makes one out of every dot, and a
/// scalarized memory element is `mem.<index>`, so `_share$0` is a shape a
/// design could in principle spell. Lengthen the prefix until nothing does.
pub(crate) fn fresh_prefix(names: &BTreeMap<String, usize>, base: &str) -> String {
    let mut prefix = base.to_string();
    while names
        .keys()
        .any(|n| mangle(n).starts_with(&format!("{prefix}$")))
    {
        prefix.insert(0, '_');
    }
    prefix
}

/// How a `/` or `%` divisor reaches nuXmv.
///
/// Both spellings are value-exact: [`lower_arith`]'s `good` guard already
/// selects the all-x result of clause 11.4.1 whenever the divisor is zero, so
/// what stands in for zero is never observed. They differ only in what nuXmv's
/// model build can do with them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DivisorEncoding {
    /// [`safe_divisor`]'s `b | is_zero(b)`: an ordinary operand, no extra
    /// state. Right for every design that builds, which is nearly all of them.
    #[default]
    BitTrick,
    /// [`OpaqueDivisors`]: a fresh `VAR` per distinct divisor, pinned by an
    /// `INVAR`. The fallback for a model nuXmv refuses to build.
    Opaque,
}

/// Divisors hoisted into fresh `VAR`s, each pinned to its expression by an
/// `INVAR`: the channel a `DEFINE` cannot provide, because nuXmv inlines a
/// `DEFINE` and then folds it.
///
/// nuXmv 2.2.0 refuses to build a model in which it believes a `/` divisor is
/// zero, and on a large enough model it comes to believe that about
/// [`safe_divisor`], whose value is never zero. Measured on `pr2673846.v`, the
/// corpus's one such file, the belief is not a property of the divisor's shape
/// (an is-zero test written `(((b | -b) >> w-1) + 1) & 1` fails identically),
/// nor of the `!= 0` guard the division sits under (deleting it changes
/// nothing), nor of the divisor's own dependency cone (that cone, extracted
/// into a standalone model, builds).
///
/// It takes the surrounding model, so there is no cheap syntactic predictor
/// and the encoding is chosen by retry: nuXmv reports the refusal at model
/// build, deterministically, before any solving (0.3 s on that file, against
/// 92 s for a build that succeeds), so a design that does not trip it pays
/// nothing. See `nuxmv::check_ir_with`.
///
/// A `VAR` is the only leaf nuXmv cannot fold. It is not free (40
/// unconstrained bits per distinct divisor, functionally pinned), so it is
/// never the default.
#[derive(Debug, Default)]
pub(crate) struct OpaqueDivisors {
    /// `(pinning body, width)` per bound divisor, in binding order.
    pub(crate) bound: RefCell<Vec<(String, usize)>>,
    /// Divisor value rail -> its index in `bound`, so one divisor costs one
    /// `VAR` however many times the design divides by it.
    pub(crate) index: RefCell<BTreeMap<String, usize>>,
    pub(crate) prefix: String,
}

impl OpaqueDivisors {
    /// The `VAR` name standing in for divisor rail `val`, binding it first if
    /// it is new. The pinned value is `val` itself wherever `val` is non-zero
    /// and 1 where it is not, so no division by zero exists to be found.
    pub(crate) fn bind(&self, val: &str, w: usize) -> String {
        let mut index = self.index.borrow_mut();
        let next = index.len();
        let i = *index.entry(val.to_string()).or_insert_with(|| {
            let body = ite(&format!("({val} != {})", zeros(w)), val, &const_word(w, 1));
            self.bound.borrow_mut().push((body, w));
            next
        });
        format!("{}${i}", self.prefix)
    }

    /// The `VAR` declarations and the `INVAR` that pins them, or nothing when
    /// no divisor was hoisted. Emitted after the sections that use the names:
    /// SMV is declarative, and the pinning bodies refer to `DEFINE`s of their
    /// own.
    pub(crate) fn section(&self) -> String {
        let bound = self.bound.borrow();
        if bound.is_empty() {
            return String::new();
        }
        let mut out = String::from("VAR -- opaque divisors\n");
        for (i, (_, w)) in bound.iter().enumerate() {
            emit!(out, "  {}${i} : unsigned word[{w}];", self.prefix);
        }
        out.push_str("INVAR\n");
        let pins: Vec<String> = bound
            .iter()
            .enumerate()
            .map(|(i, (body, _))| format!("  {}${i} = {body}", self.prefix))
            .collect();
        emit!(out, "{};", pins.join(" &\n"));
        out
    }
}

impl SharedDefines {
    /// The name `body` is bound to, binding it first if it is new.
    pub(crate) fn bind(&self, body: &str) -> String {
        let mut index = self.index.borrow_mut();
        let next = index.len();
        let i = *index.entry(body.to_string()).or_insert_with(|| {
            self.bound.borrow_mut().push(body.to_string());
            next
        });
        format!("{}${i}", self.prefix)
    }

    /// The `DEFINE` section for everything bound so far, in binding order (a
    /// binding may refer to an earlier one, and a `DEFINE` is an equation, so
    /// the order is for determinism and reading, not for scoping).
    pub(crate) fn section(&self) -> String {
        let bound = self.bound.borrow();
        if bound.is_empty() {
            return String::new();
        }
        let mut out = String::from("DEFINE -- shared operands\n");
        for (i, body) in bound.iter().enumerate() {
            emit!(out, "  {}${i} := {body};", self.prefix);
        }
        out
    }
}

/// Everything [`emit_expr`] needs beyond the expression itself: the width of
/// every leaf name, which copy of the state to read, and the pool the shared
/// operand bindings land in.
#[derive(Debug, Clone, Default)]
pub struct ExprCtx {
    /// Shared, not owned: a context is cloned per view and per position of a
    /// composed atomic run, and a design can declare tens of thousands of
    /// names, so deep-copying the map at each of them is quadratic in the
    /// design.
    pub(crate) widths: Rc<BTreeMap<String, usize>>,
    pub(crate) view: RailView,
    /// Where each staged name's value currently lives. `None` outside a
    /// composed atomic run, where [`RailView::Staged`] is never used.
    pub(crate) staged: Option<Rc<StagedDefs>>,
    pub(crate) shared: Rc<SharedDefines>,
    /// How `/` and `%` reach nuXmv, and the pool the [`DivisorEncoding::Opaque`]
    /// spelling binds into.
    pub(crate) divisors: DivisorEncoding,
    pub(crate) opaque: Rc<OpaqueDivisors>,
    /// Whether the rails spell `z` apart from `x`.
    pub(crate) xz: XzMode,
}

impl ExprCtx {
    /// Build the width environment from `( declared … ) ∪ ( inputs … )`.
    pub fn new(design: &Design) -> Self {
        let mut widths = BTreeMap::new();
        for v in design.declared.iter().chain(design.inputs.iter()) {
            widths
                .entry(base_name(v).to_string())
                .or_insert_with(|| word_width(v));
        }
        let shared = SharedDefines {
            prefix: fresh_prefix(&widths, "_share"),
            ..SharedDefines::default()
        };
        let opaque = OpaqueDivisors {
            prefix: fresh_prefix(&widths, "_nz"),
            ..OpaqueDivisors::default()
        };
        Self {
            widths: Rc::new(widths),
            view: RailView::Current,
            staged: None,
            shared: Rc::new(shared),
            divisors: DivisorEncoding::default(),
            opaque: Rc::new(opaque),
            xz: XzMode::default(),
        }
    }

    /// The same environment lowering `/` and `%` under `divisors`.
    pub fn with_divisors(mut self, divisors: DivisorEncoding) -> Self {
        self.divisors = divisors;
        self
    }

    /// The same environment spelling unknown bits under `xz`.
    pub fn with_xz(mut self, xz: XzMode) -> Self {
        self.xz = xz;
        self
    }

    /// Read the `$prev_*` / `next(...)` copy instead of the current one.
    pub fn with_view(mut self, view: RailView) -> Self {
        self.view = view;
        self
    }

    /// The reaching definitions a [`RailView::Staged`] read resolves against.
    /// Built once per process by
    /// [`emit_atomic_chain`](Model::emit_atomic_chain) and mutated in place as
    /// its walk enters and leaves positions, so one context serves the whole
    /// run.
    pub(crate) fn with_staged(mut self, staged: &Rc<StagedDefs>) -> Self {
        self.staged = Some(Rc::clone(staged));
        self
    }

    /// The reaching definitions, if this context is inside a composed run.
    pub(crate) fn staged(&self) -> Option<&StagedDefs> {
        self.staged.as_deref()
    }

    /// The `DEFINE` section holding every operand bound while lowering through
    /// this context (or one of its [`with_view`](Self::with_view) clones).
    /// Emitted once, after everything that lowers expressions has run.
    pub fn shared_defines(&self) -> String {
        self.shared.section()
    }

    /// The `VAR` / `INVAR` section holding every divisor hoisted while lowering
    /// through this context. Empty under [`DivisorEncoding::BitTrick`].
    pub fn opaque_divisors(&self) -> String {
        self.opaque.section()
    }

    /// Declared width of a source (dotted, unmangled) name.
    pub fn width_of(&self, name: &str) -> Option<usize> {
        self.widths.get(name).copied()
    }

    /// The `(val, kwn)` SMV names for one source name under the current view.
    pub(crate) fn rails(&self, name: &str) -> (String, String) {
        view_rails(self.view, &mangle(name), self.staged())
    }
}

/// The naming prefix an already-mangled name `m` takes under `view`, before
/// the per-view suffix (`$val`, `$prev_val`, ...) or wrapping (`next(...)`) is
/// applied. Identity for every view except [`Staged`](RailView::Staged), which
/// routes through the run's per-stage namespace instead of `m` itself.
/// Factored out so [`view_rails`] and [`Model::base_rails`]'s `$nba_*` names
/// (which have no `next(...)`/`$prev_*` counterpart) share one prefix rule.
///
/// Under `Staged` the routing is a lookup, not a format: `staged` holds the
/// definition of `m` on this `rail` that reaches the position being lowered,
/// and a name with none resolves to the base rail because the run has not
/// touched it. With no environment at all the position's own slot is named,
/// the shape a caller wanting the names a statement writes (rather than a
/// model) asks for, and never a path that emits.
pub(crate) fn view_prefix(
    view: RailView,
    m: &str,
    staged: Option<&StagedDefs>,
    rail: Rail,
) -> String {
    match view {
        RailView::Staged { proc, at } => match staged {
            Some(defs) => defs.prefix(rail, m).unwrap_or_else(|| m.to_string()),
            None => format!("p{proc}$q{at}${m}"),
        },
        _ => m.to_string(),
    }
}

/// The `(val, kwn)` SMV names for an already-mangled name under `view`: the
/// single source of truth for the view -> name mapping, shared by
/// [`ExprCtx::rails`] (expression leaves) and [`Model::base_rails`] (the
/// part-select splice base), so the two never drift apart.
pub(crate) fn view_rails(view: RailView, m: &str, staged: Option<&StagedDefs>) -> (String, String) {
    let p = view_prefix(view, m, staged, Rail::Val);
    match view {
        RailView::Current | RailView::Staged { .. } => (format!("{p}$val"), format!("{p}$kwn")),
        RailView::Prev => (format!("{p}$prev_val"), format!("{p}$prev_kwn")),
        RailView::Next => (format!("next({p}$val)"), format!("next({p}$kwn)")),
        RailView::New => (format!("{p}$new_val"), format!("{p}$new_kwn")),
    }
}

// SMV constant / syntax helpers
//
// Constants are emitted in nuXmv binary word syntax `0ub<width>_<bits>`, not
// decimal: an x bit has no decimal spelling, and the binary form makes the
// two rails of a literal a pure textual transcription of its bits.

pub(crate) fn ones(w: usize) -> String {
    format!("0ub{w}_{}", "1".repeat(w))
}

pub(crate) fn zeros(w: usize) -> String {
    format!("0ub{w}_{}", "0".repeat(w))
}

/// Zero-extend a value rail and ones-extend a known-mask rail by `k` bits: the
/// dual-rail zero-extension rule shared by [`DualRail::fit`] (assignment
/// widening) and [`Lowered::widen`]'s non-constant fallback (operator operand
/// widening), factored out so the extension formula lives in one place.
pub(crate) fn zero_extend_pair(val: &str, kwn: &str, k: usize) -> (String, String) {
    (
        format!("({} :: {})", zeros(k), val),
        format!("({} :: {})", ones(k), kwn),
    )
}

/// Sign-extend one rail by `k` bits, back into an unsigned word: nuXmv's
/// `extend` replicates the top bit of a signed word and zero-fills an
/// unsigned one, and every rail this module produces is unsigned, so the cast
/// has to be introduced for the extension and undone straight after
/// ([`Lowered::widen_signed`]). Verified against nuXmv 2.2.0 by
/// `signed_operators_match_the_lrm_answers_in_nuxmv`.
pub(crate) fn sign_extend(rail: &str, k: usize) -> String {
    format!("unsigned(extend(signed({rail}), {k}))")
}

/// `n` as a `w`-bit binary word constant (low `w` bits).
pub(crate) fn const_word(w: usize, n: usize) -> String {
    let bits: String = (0..w)
        .rev()
        .map(|i| {
            if i < usize::BITS as usize && n & (1usize << i) != 0 {
                '1'
            } else {
                '0'
            }
        })
        .collect();
    format!("0ub{w}_{bits}")
}

/// Bits needed to represent `n` (at least 1).
pub(crate) fn bit_len(n: usize) -> usize {
    ((usize::BITS - n.leading_zeros()) as usize).max(1)
}

/// Boolean -> `word[1]`.
pub(crate) fn word1(cond: &str) -> String {
    format!("word1({cond})")
}

/// A two-armed SMV `case` expression, always parenthesised so it composes.
pub(crate) fn ite(cond: &str, then: &str, els: &str) -> String {
    format!("(case {cond} : {then}; TRUE : {els}; esac)")
}

/// `n` as an `INT_WIDTH`-bit (or wider, if it does not fit) bit vector,
/// MSB first.
pub(crate) fn number_bits(n: usize) -> Vec<Bit> {
    let w = bit_len(n).max(INT_WIDTH).min(usize::BITS as usize);
    (0..w)
        .rev()
        .map(|i| Bit::from(n & (1usize << i) != 0))
        .collect()
}

// The internal lowering result
