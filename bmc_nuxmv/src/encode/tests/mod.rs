//! Encoder unit tests, one module per thing they are a spec for. Reading the
//! module list is meant to be the fastest way to see which behaviours are
//! pinned and where the paper stops.
//!
//! | module | spec for | tests |
//! |---|---|---|
//! | [`state`] | `model/state.rs` — `σ`'s `VAR` block, `σ₀`'s `INIT`, and the widths both are sized by | 22 |
//! | [`targets`] | `Model::targets` / `Model::base_rails` — what a word-level write lands on | 5 |
//! | [`flatten`] | `flatten.rs` — a body into positions, native loop heads included | 12 |
//! | [`expr`] | `rails.rs` / `lower.rs` at the text level: the shape `emit_expr` builds | 51 |
//! | [`expr_nuxmv`] | the same, checked against the LRM by running nuXmv on the answer | 14 |
//! | [`resolve`] | `lower_resolve` — LRM 6.6's three tables, both `XzMode`s, checked in nuXmv | 5 |
//! | [`rules_time`] | `Model::rule_time` — how `t` advances and where it stutters | 1 |
//! | [`rules_upd`] | `Model::upd` — `trigger(ee, σ, σ')` and the wake it drives | 5 |
//! | [`rules_sched`] | the eligibility `INVAR`: one premise per rule, and never a deadlock | 2 |
//! | [`rules_order`] | `Model::order` — `<_σ`, free by default, source order on request | 4 |
//! | [`probes`] | `Probe`, and one whole emitted module loaded into nuXmv | 6 |
//! | [`ext_atomic`] | `ext/atomic.rs` — rule Always', its `DEFINE` graph and its budget | 50 |
//! | [`ext_bundled`] | `ext/bundled.rs` — rule ContAssign' and its two interaction refusals | 10 |
//! | [`ext_finish`] | `ext/finish.rs` — the halt, and its absence when nothing can halt | 3 |
//! | [`ext_fuse_nba`] | `ext/fuse_nba.rs` — the quiescent fold, off by default | 1 |
//! | [`ext_comb_start`] | `ext/comb_start.rs` — LRM 9.2.2.2, off by default | 5 |
//! | [`ext_jump_to_deadline`] | `ext/jump_to_deadline.rs` — `t` to the earliest deadline | 3 |
//! | [`ext_relative`] | `ext/relative_time.rs` — countdowns instead of absolute `t`, so there is no horizon | 10 |
//!
//! Rules with no module of their own are covered where their output is read:
//! rule ContAssign and rule Always through [`targets`], [`flatten`] and
//! [`rules_sched`], rule NBA through [`targets`] and [`ext_atomic`].
//!
//! Everything below is shared: the IR parsers, the SMV line accessors and the
//! fixtures more than one module builds on. Each module reads them through
//! `use super::*`.

mod expr;
mod expr_nuxmv;
mod ext_atomic;
mod ext_bundled;
mod ext_comb_start;
mod ext_finish;
mod ext_fuse_nba;
mod ext_jump_to_deadline;
mod ext_relative;
mod flatten;
mod probes;
mod resolve;
mod rules_order;
mod rules_sched;
mod rules_time;
mod rules_upd;
mod state;
mod targets;

use super::*;

use crate::ast::{
    AtomicSet, BinaryOp, Bit, Block, Expression, Label, ProceduralKind, Statement, UnaryOp, Value,
    Variable,
};

/// Parse VS IR into a `Design`; panics if malformed.
fn parse(ir: &str) -> Design {
    crate::check(ir).expect("IR should parse")
}

/// `VAR` declaration lines for `name` (not a bare substring count,
/// which would also match `DEFINE`/`ASSIGN` uses).
fn var_declarations<'a>(smv: &'a str, name: &str) -> Vec<&'a str> {
    let head = format!("{name} : ");
    smv.lines()
        .map(str::trim)
        .filter(|l| l.starts_with(&head) && l.ends_with(';'))
        .collect()
}

/// Two processes parked on `#30` and `#40`, so the design's time bound is
/// 40 and the pending deadlines are 30 and 40.
const TWO_DEADLINES_IR: &str = "( block 0 ( initial ( delay 30 ( := top.r 1'b1 ) ) ) )\n\
                                    ( block 1 ( initial ( delay 40 ( := top.s 1'b1 ) ) ) )\n\
                                    ( inputs )\n\
                                    ( declared top.r[1] top.s[1] )\n";

// `( finish )`: the global halt

/// One `initial` that halts, one `always` and one `assign` that do not:
/// the halt has to reach all three.
fn halting_design() -> Design {
    parse(
        "( block 0 ( initial ( finish ) ) )
             ( block 1 ( always ( := top.a top.b ) ) )
             ( block 2 ( assign top.b top.a ) )
             ( declared top.a[0] top.b[0] )",
    )
}

// Worked examples of increasing complexity; copy the shape for new tests.

/// Width environment over named `(variable, width)` pairs.
fn ctx(vars: &[(&str, usize)]) -> ExprCtx {
    let mut d = Design::new();
    for (n, w) in vars {
        d.declared.push(Variable::Sized {
            name: (*n).into(),
            size: *w,
        });
    }
    ExprCtx::new(&d)
}

fn lowered(e: &Expression, vars: &[(&str, usize)]) -> DualRail {
    emit_expr(e, &ctx(vars)).expect("expression should lower")
}

/// [`lowered`] against an existing context. The nuXmv models below lower
/// many expressions into one module and so must bind every shared operand
/// in one pool (two pools would spell two bodies `_share$0`) and emit that
/// pool's section alongside them.
fn lowered_in(e: &Expression, c: &ExprCtx) -> DualRail {
    emit_expr(e, c).expect("expression should lower")
}

// emit_expr: leaves, widths, signedness

/// Sized literal from a bit string, MSB first (`"1x0z"`).
fn bv(bits: &str) -> Expression {
    let b: Vec<Bit> = bits
        .chars()
        .map(|c| match c {
            '0' => Bit::Zero,
            '1' => Bit::One,
            'x' => Bit::X,
            'z' => Bit::Z,
            other => panic!("bad bit `{other}`"),
        })
        .collect();
    Expression::Value(Value::BV {
        width: b.len(),
        signed: false,
        bits: b,
    })
}

fn signed_bv(bits: &str) -> Expression {
    match bv(bits) {
        Expression::Value(Value::BV { width, bits, .. }) => Expression::Value(Value::BV {
            width,
            signed: true,
            bits,
        }),
        _ => unreachable!(),
    }
}

fn bin(op: BinaryOp, l: Expression, r: Expression) -> Expression {
    Expression::Binary {
        op,
        left: Box::new(l),
        right: Box::new(r),
    }
}

fn un(op: UnaryOp, e: Expression) -> Expression {
    Expression::Unary {
        op,
        expr: Box::new(e),
    }
}

/// A right-nested `?` chain `depth` levels deep, as a continuous assign:
/// the shape `sv2vs` gives a parameter-selecting table.
fn nested_conditional_ir(depth: usize) -> String {
    let mut e = String::from("4'b0000");
    for i in 0..depth {
        e = format!("( ? ( == top.s 4'b{:04b} ) 4'b0001 {e} )", i % 16);
    }
    format!(
        "( block 0 ( assign top.y {e} ) ) \
             ( inputs top.s[4] ) ( declared top.y[4] )"
    )
}

/// The same, for a binary operator: `( <op> top.s ( <op> top.s ... ) )`.
fn nested_binary_ir(op: &str, depth: usize) -> String {
    let mut e = String::from("4'b0000");
    for _ in 0..depth {
        e = format!("( {op} top.s {e} )");
    }
    format!(
        "( block 0 ( assign top.y {e} ) ) \
             ( inputs top.s[4] ) ( declared top.y[4] )"
    )
}

// emit_expr, nuXmv ground truth: the first test proves every operator
// class type-checks as nuXmv 2.2.0 word syntax, the second that the
// x-rules evaluate to the LRM's answers. Both skipped without nuXmv on PATH.

fn assert_nuxmv_holds(model: &str) {
    if !crate::nuxmv::nuxmv_available() {
        eprintln!("skipping: nuXmv not on PATH");
        return;
    }
    match crate::nuxmv::run_bmc(model, 0) {
        Ok(crate::nuxmv::Verdict::Holds { .. }) => {}
        other => panic!("nuXmv rejected or falsified the model:\n{model}\n---\n{other:?}"),
    }
}

// `z` as its own value

/// The mode the split needs, over a fresh context.
fn split_ctx(vars: &[(&str, usize)]) -> ExprCtx {
    ctx(vars).with_xz(XzMode::Split)
}

// emit_trans, the micro-step machinery: body flattening, the `trigger` edge
// predicate, wake-keying, assignment targets, INIT and the scheduler
// eligibility INVAR. Mostly test the emitted property rather than whole lines,
// except where the text simply is the property (INVAR clauses are the SOS
// premises transliterated).

/// `v = <1-bit literal>`.
fn blocking(name: &str, bit: usize) -> Statement {
    Statement::BlockingAssign {
        left: Expression::Var(name.into()),
        right: Expression::from(bit),
    }
}

/// A constant select bound / delay amount.
fn num(n: usize) -> Box<Expression> {
    Box::new(Expression::Value(Value::Number(n)))
}

/// The `<name> := ...;` DEFINE (or `ASSIGN`) statement of an emitted module,
/// so a test can assert on one definition instead of the whole text.
///
/// A `case` is emitted over several lines when it is wide or when its arms
/// carry provenance comments, so the statement is gathered to its terminating
/// `;` and flattened back to the one-line form — layout and comments are not
/// what these tests are a spec for.
fn define_line(smv: &str, name: &str) -> String {
    let head = format!("{name} :=");
    let mut lines = smv
        .lines()
        .map(str::trim)
        .skip_while(|l| !l.starts_with(&head));
    let first = lines
        .next()
        .unwrap_or_else(|| panic!("no `{name} :=` line in:\n{smv}"));
    let mut stmt = vec![first];
    let mut open = case_depth(first);
    while open > 0 {
        let l = lines.next().expect("an unterminated `case`");
        open += case_depth(l);
        stmt.push(l);
    }
    flatten_smv(&stmt)
}

/// What `l` does to the `case` nesting depth. Only at depth 0 does a trailing
/// `;` end a statement rather than one of its arms.
fn case_depth(l: &str) -> isize {
    l.matches("(case").count() as isize - l.matches("esac").count() as isize
}

/// The body of the single `INVAR` section (the scheduler's eligibility
/// conjunction), without its terminating `;`.
fn invar_section(smv: &str) -> String {
    const HEAD: &str = "\nINVAR\n";
    let start = smv.find(HEAD).expect("an INVAR section") + HEAD.len();
    let rest = &smv[start..];
    let body = &rest[..rest.find(';').expect("INVAR terminator")];
    flatten_smv(&body.lines().map(str::trim).collect::<Vec<_>>())
}

/// Emitted lines back to one line: provenance comments dropped, the rest
/// joined by a single space. That is exactly the text a one-line `case` has,
/// so a test reads the same string whichever way the arm was laid out.
fn flatten_smv(lines: &[&str]) -> String {
    lines
        .iter()
        .map(|l| l.split(" -- ").next().unwrap_or(l).trim())
        .filter(|l| !l.is_empty() && !l.starts_with("--"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The `trigger` truth table as an SMV model over one 1-bit name, all four
/// `(val, kwn)` words free so every `(σ, σ')` pair is reachable at `-k 0`.
/// `sabotage` flips one row's expected answer, letting the caller prove
/// that row is reachable rather than a vacuously-true implication.
fn trigger_table_model(sabotage: Option<(char, char)>) -> String {
    let d = parse("( inputs top.c[0] ) ( declared top.y[0] )");
    let m = Model::build(&d).expect("encodable");
    let e = Expression::Var("top.c".into());
    let trig = |edge: &'static Edge| {
        m.trigger(&Trig::Item { edge, expr: &e })
            .expect("triggerable")
    };

    let mut model = String::from("MODULE main\nVAR\n");
    for w in ["val", "kwn", "new_val", "new_kwn"] {
        emit!(model, "  top$c${w} : unsigned word[1];");
    }
    emit!(model, "DEFINE pos_t := {};", trig(&Edge::Pos));
    emit!(model, "DEFINE neg_t := {};", trig(&Edge::Neg));
    emit!(model, "DEFINE both_t := {};", trig(&Edge::Both));
    emit!(model, "DEFINE lvl_t := {};", trig(&Edge::Level));

    // `σ(e)` / `σ'(e)` is 0, 1 or x (z folds into x).
    let is = |view: &str, bit: char| match bit {
        'x' => format!("(top$c${view}kwn = 0ub1_0)"),
        b => format!("(top$c${view}kwn = 0ub1_1 & top$c${view}val = 0ub1_{b})"),
    };
    // (old, new, posedge, negedge). `edge` is their disjunction and a level
    // fires on any change, so both follow from the first two columns.
    let table = [
        ('0', '0', false, false),
        ('0', '1', true, false),
        // x-case: σ(e) = 0 ∧ σ'(e) ≠ 0, a 0->x transition is a posedge,
        // both in the paper's definition and in IEEE 1800-2023 9.4.2,
        // Table 9-2: "A posedge shall be detected on the transition from 0
        // to x, z, or 1, and from x or z to 1".
        ('0', 'x', true, false),
        ('1', '0', false, true),
        ('1', '1', false, false),
        ('1', 'x', false, true),
        // x-case: σ(e) = x ∧ σ'(e) = 1, an x->1 transition is a posedge.
        ('x', '1', true, false),
        ('x', '0', false, true),
        ('x', 'x', false, false),
    ];
    let mut props = Vec::new();
    for (old, new, mut p, n) in table {
        if sabotage == Some((old, new)) {
            p = !p;
        }
        let state = format!("({} & {})", is("", old), is("new_", new));
        let level = old != new;
        props.push(format!(
            "({state} -> (pos_t = {} & neg_t = {} & both_t = {} & lvl_t = {}))",
            smv_bool(p),
            smv_bool(n),
            smv_bool(p || n),
            smv_bool(level)
        ));
    }
    model.push_str(&m.cur.shared_defines());
    emit!(model, "INVARSPEC {};", props.join(" & "));
    model
}

fn smv_bool(b: bool) -> &'static str {
    if b { "TRUE" } else { "FALSE" }
}

// --- assignment targets -------------------------------------------------

/// A model over `top.x[4]`, `top.a[2]`, `top.b[2]`, `top.d[4]`.
fn d4_design() -> Design {
    parse("( inputs ) ( declared top.x[4] top.a[2] top.b[2] top.d[4] )")
}

// --- the priority order `<_σ` -------------------------------------------

/// Two processes and a continuous assign, all independent: three scheduler
/// actions in source order.
const THREE_PROC_IR: &str = "\
        ( block 0 ( initial ( := top.a 1'b1 ) ) )
        ( block 1 ( always ( event ( top.a ) ( := top.b 1'b1 ) ) ) )
        ( block 2 ( assign top.w top.b ) )
        ( inputs ) ( declared top.a[0] top.b[0] top.w[0] )";

// --- the progress / vacuity probes ---------------------------------

/// The IR behind `tests/sv/dead_parked.sv`: `stuck` is declared, never
/// driven, so no posedge is ever detected on it and the process parks at
/// position 1 forever. Running the body even once would raise `a`, so a
/// `Holds` here is proof that it never ran.
const DEAD_IR: &str = "\
( block 0 ( always ( event ( ( posedge top.stuck ) ) \
( ls ( := top.q 1'b1 ) ( assert ( === top.q 1'b0 ) ) ) ) ) )
( inputs top.clk[0] ) ( declared top.stuck[0] top.q[0] )";

/// The same design with the event control on the free input `clk`, which
/// the model checker can toggle, so the body does run, and the assertion
/// both is reached and fails.
const LIVE_IR: &str = "\
( block 0 ( always ( event ( ( posedge top.clk ) ) \
( ls ( := top.q 1'b1 ) ( assert ( === top.q 1'b0 ) ) ) ) ) )
( inputs top.clk[0] ) ( declared top.stuck[0] top.q[0] )";

// Resolving, validating and bounding `( atomic ... )`.
//
// These drive `Model::build` directly, since the top-level gate would
// otherwise mask every validation diagnostic behind the blanket "unsupported"
// message, checked separately in `atomic_gate_still_refuses_at_the_top_level`
// below.

/// A 1-bit literal `Expression`, for hand-built `Design`s in the atomic
/// tests below (`Value` has no bare `Bit` constructor).
fn lit(bit: Bit) -> Expression {
    Expression::Value(Value::BV {
        width: 1,
        signed: false,
        bits: vec![bit],
    })
}

// A `Branch` on a closed condition contributes only the arm it takes.
// The refusal must survive wherever the condition is genuinely
// data-dependent, and the fold must agree with `emit_trans`'s own arm
// choice, pinned against nuXmv in
// `const_fold_agrees_with_emit_trans_on_closed_conditions` below.

/// `always if (<cond>) begin #1; x = 1'b1; end`, the corpus shape
/// (`always3.1.5A`). The `if` has no `else`, and it is that missing arm
/// that returns to position 1 with no delay, closing a 1 -> 5 -> 1 cycle in
/// the raw successor graph. Positions: 1 branch, 2 delay, 3 its noop,
/// 4 assign, 5 the synthesised else.
fn constant_branch_ir(cond: &str) -> String {
    format!(
        "( block 0 ( always ( if {cond} ( ls ( delay 1 ( noop ) ) \
             ( := top.x 1'b1 ) ) ) ) ) \
             ( inputs top.c[0] ) ( declared top.x[0] ) ( atomic 0 1 2 3 4 5 )"
    )
}

// Resolving, validating and firing `( bundled ... )`, rule ContAssign'.

/// Two continuous assignments reading one common name and driving
/// separate targets: the paper's ¶Bundled shape (independent bit slices),
/// with the trailer as a parameter.
fn bundled_ir(trailer: &str) -> String {
    format!(
        "( block 0 ( assign top.p top.s ) ) \
             ( block 1 ( assign top.q top.s ) ) \
             ( inputs top.s[0] ) ( declared top.p[0] top.q[0] ){trailer}"
    )
}

// The composed `step*_{l,A}` transition, indexed by position:
// `p0$q{k}$live` is "the run reached `k`", a write at `k` defines
// `p0$q{k}$v$...`, a merge of two in-run paths defines `p0$m{k}$v$...`, and
// `emit_relation` consumes `p0$a$...`, the merge over where the run can
// stop. All DEFINEs over `σ`, rule Always' adds no ghost state.

/// A straight-line run of `n` assignments under `always_comb`, with `A`
/// covering the whole flattened body (`n` assignments + the synthesised
/// wait).
fn straight_line_atomic(n: usize) -> String {
    let body: String = (0..n)
        .map(|k| format!("( := top.x{k} top.c ) "))
        .collect::<String>();
    let decls: String = (0..n).map(|k| format!("top.x{k}[0] ")).collect::<String>();
    let positions: String = (1..=n + 1).map(|k| format!("{k} ")).collect::<String>();
    format!(
        "( block 0 ( always_comb ( ls {body} ) ) ) ( inputs top.c[0] ) \
             ( declared {decls} ) ( atomic 0 {positions} )"
    )
}

/// A run of `n` `#1`-separated assignments to distinct names under
/// `initial`, with `A` covering the whole flattened body.
///
/// The shape the ceiling is for: every delay parks the process, so the
/// composed transition can stop in `n` different places and each of them has
/// to say what all `n` names are, the exit merge, the one term still
/// quadratic in the design. A straight-line body of the same length is linear
/// and no longer reaches the ceiling at all.
fn parked_atomic(n: usize) -> String {
    let body: String = (0..n)
        .map(|k| format!("( delay 1 ( := top.x{k} top.c ) ) "))
        .collect::<String>();
    let decls: String = (0..n).map(|k| format!("top.x{k}[0] ")).collect::<String>();
    let positions: String = (1..=2 * n).map(|k| format!("{k} ")).collect::<String>();
    format!(
        "( block 0 ( initial ( ls {body} ) ) ) ( inputs top.c[0] ) \
             ( declared {decls} ) ( atomic 0 {positions} )"
    )
}

// A stage emits rails only for what the run can write, and a read of
// anything else resolves to the base name, the run never
// touches it, so stage 0 and stage N are the same value. The permissive
// mistake (staging a name whose rail is never defined, or not staging
// one the run did write) still produces a model that checks and returns a
// verdict, so these are text-level and deliberately two-sided.

/// Is there a `DEFINE` of `name` at all?
fn has_define(smv: &str, name: &str) -> bool {
    let head = format!("{name} :=");
    smv.lines().map(str::trim).any(|l| l.starts_with(&head))
}

// --- always_comb's time-zero trigger (LRM 9.2.2.2) ----------------------

/// An `always_comb` at the lowest label, so source order alone would fire it
/// first, which is exactly what 9.2.2.2 forbids.
const COMB_FIRST_IR: &str = "\
        ( block 0 ( always_comb ( := top.y top.a ) ) )
        ( block 1 ( initial ( := top.a 1'b1 ) ) )
        ( block 2 ( always ( event ( top.a ) ( := top.b 1'b1 ) ) ) )
        ( inputs ) ( declared top.a[0] top.b[0] top.y[0] )";

fn comb_last(design: &Design) -> String {
    encode_opts(
        design,
        EncodeOptions {
            comb_start: CombStart::AfterProceduresStarted,
            ..EncodeOptions::default()
        },
    )
    .expect("encodable")
}
