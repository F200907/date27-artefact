//! Higher-level "instance -> expected verdict" tests: each test states a VS IR
//! design and the verdict BMC should return, against the single safety
//! property `INVARSPEC !a` (the paper's assertion flag; see
//! `encode::emit_invarspec`). A design's `assert(e)` statements feed `a`, and
//! `!a` is violated exactly when some reachable state fails an assertion.
//!
//! Most tests below come in a `Holds`/`Violated` pair: a `Holds` alone proves
//! nothing (a dead transition relation satisfies every safety property
//! vacuously), so the holding half is paired with the same design with its
//! assertion negated, which must produce a counterexample. A `Holds` also
//! requires `check_progress().assert_reached == Some(_)`, so a vacuous pass
//! is caught even without a twin.

use bmc_nuxmv::encode::{EncodeOptions, Fusion, TimeRule};
use bmc_nuxmv::nuxmv::{Verdict, check_ir, check_ir_opts, check_progress, check_progress_opts};

const K: usize = 10;

/// The jump-to-deadline time rule, everything else left at the default.
const JUMP: EncodeOptions = EncodeOptions {
    order: bmc_nuxmv::encode::SchedOrder::Free,
    divisors: bmc_nuxmv::encode::DivisorEncoding::BitTrick,
    time: TimeRule::JumpToDeadline,
    fuse: Fusion::Off,
    comb_start: bmc_nuxmv::encode::CombStart::Free,
    xz: bmc_nuxmv::encode::XzMode::Merged,
};

/// The quiescent NBA fold, everything else left at the default.
const FUSE: EncodeOptions = EncodeOptions {
    order: bmc_nuxmv::encode::SchedOrder::Free,
    divisors: bmc_nuxmv::encode::DivisorEncoding::BitTrick,
    time: TimeRule::Increment,
    fuse: Fusion::Quiescent,
    comb_start: bmc_nuxmv::encode::CombStart::Free,
    xz: bmc_nuxmv::encode::XzMode::Merged,
};

/// Flip-flop fixture shared by the pair below: `always_ff` drives
/// `q <= 1'b0` on a posedge, `always_comb` asserts a property of `q`. Only
/// the assertion differs between the two tests.
fn flipflop_ir(assertion: &str) -> String {
    format!(
        "\
( block 0 ( always_ff ( event ( ( posedge top.clk ) ) ( <= top.q 1'b0 ) ) ) )
( block 1 ( always_comb ( assert {assertion} ) ) )
( inputs top.clk[0] )
( declared top.q[0] )"
    )
}

/// `q` is only ever x or the `1'b0` the flip-flop drives, so
/// `q !== 1'b1` is a genuine invariant. Expected: Holds.
#[test]
fn flipflop_never_drives_q_high_holds() {
    let verdict = check_ir(&flipflop_ir("( !== top.q 1'b1 )"), K).expect("pipeline");
    assert_eq!(verdict, Verdict::Holds { bound: K });
}

/// Perturbation twin of [`flipflop_never_drives_q_high_holds`]: negated
/// assertion, must find a counterexample once `q` is driven low.
#[test]
fn flipflop_driving_q_low_violates_the_negated_assert() {
    let verdict = check_ir(&flipflop_ir("( !== top.q 1'b0 )"), K).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "expected a counterexample, got {verdict:?}"
    );
}

// Division by zero (1800-2023 §11.4.1): the answer is x, and nuXmv has to
// survive building the model that says so.

/// `zero` is a variable whose only assignment is `1'b0`, so the divisor is
/// dynamic in the IR, and nuXmv's model build folds it to zero anyway and
/// refuses the model, unless the emitted divisor is non-zero without a case
/// analysis (see `encode::safe_divisor`). `res` must come out all-x.
///
/// The `( atomic … )` trailer is not decoration: the composed run chains the
/// stage `DEFINE`s deeply enough for nuXmv to reach the fold, and the same
/// design without it builds even on the broken encoding.
fn div_by_zero_ir(divisor: &str, assertion: &str) -> String {
    format!(
        "\
( block 0 ( initial ( ls ( := top.zero 1'b0 ) ( := top.res ( / 8'b1 {divisor} ) ) \
( if {assertion} ( assert 1 ) ( assert 0 ) ) ) ) )
( inputs )
( declared top.res[8] top.zero[1] )
( atomic 0 1 2 3 4 5 )"
    )
}

/// A dynamic divisor that is only ever zero: §11.4.1 says the result is x.
#[test]
fn dividing_by_a_dynamic_zero_builds_and_yields_x() {
    let ir = div_by_zero_ir("top.zero", "( === top.res 8'bxxxxxxxx )");
    let verdict = check_ir(&ir, K).expect("pipeline");
    assert_eq!(verdict, Verdict::Holds { bound: K });
    assert!(
        check_progress(&ir, K)
            .expect("progress")
            .assert_reached
            .is_some(),
        "vacuous: the assertion is never evaluated"
    );
}

/// Perturbation twin of [`dividing_by_a_dynamic_zero_builds_and_yields_x`]:
/// the same design asserting the answer is not x must produce a
/// counterexample, so the Holds above is not vacuous.
#[test]
fn dividing_by_a_dynamic_zero_is_not_a_defined_value() {
    let ir = div_by_zero_ir("top.zero", "( !== top.res 8'bxxxxxxxx )");
    let verdict = check_ir(&ir, K).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "expected a counterexample, got {verdict:?}"
    );
}

/// The same rule with the divisor a literal zero, which never reaches nuXmv
/// as a division at all: it is folded to the x-result while lowering.
#[test]
fn dividing_by_a_constant_zero_builds_and_yields_x() {
    let ir = div_by_zero_ir("8'b0", "( === top.res 8'bxxxxxxxx )");
    let verdict = check_ir(&ir, K).expect("pipeline");
    assert_eq!(verdict, Verdict::Holds { bound: K });
    assert!(
        check_progress(&ir, K)
            .expect("progress")
            .assert_reached
            .is_some(),
        "vacuous: the assertion is never evaluated"
    );
}

/// Perturbation twin of [`dividing_by_a_constant_zero_builds_and_yields_x`].
#[test]
fn dividing_by_a_constant_zero_is_not_a_defined_value() {
    let ir = div_by_zero_ir("8'b0", "( !== top.res 8'bxxxxxxxx )");
    let verdict = check_ir(&ir, K).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "expected a counterexample, got {verdict:?}"
    );
}

/// The zero-divisor guard must not cost the ordinary answer: 6 / 2 = 3,
/// fully known.
#[test]
fn a_non_zero_dynamic_divisor_still_divides() {
    let ir = "\
( block 0 ( initial ( ls ( := top.two 8'b10 ) ( := top.res ( / 8'b110 top.two ) ) \
( if ( === top.res 8'b11 ) ( assert 1 ) ( assert 0 ) ) ) ) )
( inputs )
( declared top.res[8] top.two[8] )
( atomic 0 1 2 3 4 5 )";
    let verdict = check_ir(ir, K).expect("pipeline");
    assert_eq!(verdict, Verdict::Holds { bound: K });
    assert!(
        check_progress(ir, K)
            .expect("progress")
            .assert_reached
            .is_some(),
        "vacuous: the assertion is never evaluated"
    );
}

// The same rule under the fallback divisor encoding
//
// `DivisorEncoding::Opaque` is what `check_ir` re-encodes with when nuXmv
// refuses to build a model over `safe_divisor`. It replaces the divisor with a
// fresh `VAR` pinned by an `INVAR`, which is a change to the model, so
// §11.4.1's answer has to be pinned against nuXmv again, not argued. These run
// the encoding directly rather than through the retry, because the one corpus
// file that triggers the retry needs minutes at bound 0.

/// Run `ir` at `k` under the fallback divisor encoding.
fn check_ir_opaque(ir: &str, k: usize) -> Verdict {
    let design = bmc_nuxmv::check(ir).expect("IR should parse");
    let smv = bmc_nuxmv::encode::encode_opts(
        &design,
        bmc_nuxmv::encode::EncodeOptions {
            divisors: bmc_nuxmv::encode::DivisorEncoding::Opaque,
            ..Default::default()
        },
    )
    .expect("encode");
    assert!(
        smv.contains("VAR -- opaque divisors"),
        "the fallback encoding hoisted no divisor, so this proves nothing"
    );
    bmc_nuxmv::nuxmv::run_bmc(&smv, k).expect("nuXmv")
}

/// A zero divisor is still x once the divisor is a pinned `VAR`.
#[test]
fn an_opaque_divisor_keeps_the_zero_divisor_x_rule() {
    let ir = div_by_zero_ir("top.zero", "( === top.res 8'bxxxxxxxx )");
    assert_eq!(check_ir_opaque(&ir, K), Verdict::Holds { bound: K });
}

/// Perturbation twin of [`an_opaque_divisor_keeps_the_zero_divisor_x_rule`]:
/// asserting the answer is not x must produce a counterexample, so the
/// Holds above is not vacuous.
#[test]
fn an_opaque_divisor_by_zero_is_not_a_defined_value() {
    let ir = div_by_zero_ir("top.zero", "( !== top.res 8'bxxxxxxxx )");
    let verdict = check_ir_opaque(&ir, K);
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "expected a counterexample, got {verdict:?}"
    );
}

/// And the ordinary answer survives the hoist: 6 / 2 = 3, fully known.
#[test]
fn an_opaque_divisor_still_divides() {
    let ir = "\
( block 0 ( initial ( ls ( := top.two 8'b10 ) ( := top.res ( / 8'b110 top.two ) ) \
( if ( === top.res 8'b11 ) ( assert 1 ) ( assert 0 ) ) ) ) )
( inputs )
( declared top.res[8] top.two[8] )
( atomic 0 1 2 3 4 5 )";
    assert_eq!(check_ir_opaque(ir, K), Verdict::Holds { bound: K });
    let negated = ir.replace("( === top.res 8'b11 )", "( !== top.res 8'b11 )");
    assert!(
        matches!(check_ir_opaque(&negated, K), Verdict::Violated { .. }),
        "the Holds above would be vacuous"
    );
}

// The mid-block free-input wart, and `( atomic … )` collapsing it

/// An `always_comb` that drives `y` from free input `d` then asserts the
/// relation just established, with `( atomic … )` as a parameter. Positions
/// 1, 2, 3 are the body plus the synthesised trailing wait, so
/// `( atomic 0 1 2 3 )` is the full-body set, not a hand-picked subset.
fn mid_block_ir(atomic: &str) -> String {
    format!(
        "\
( block 0 ( always_comb ( ls ( := top.y ( ~ top.d ) ) ( assert ( === top.y ( ~ top.d ) ) ) ) ) )
( inputs top.d[0] )
( declared top.y[0] ){atomic}"
    )
}

/// Without `atomic`, the assertion is not an invariant: free inputs are
/// re-chosen every micro-step, so the model checker may flip `d` between
/// the two statements, leaving `y` holding the stale `~d`.
#[test]
fn mid_block_assertion_on_a_free_input_is_violated_without_atomic() {
    let verdict = check_ir(&mid_block_ir(""), K).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "an interruptible always_comb must be able to see `d` change mid-block, \
         got {verdict:?}"
    );
}

/// Perturbation twin of the test above, one trailer apart: with
/// `( atomic 0 1 2 3 )` the whole block is one transition, `d` is sampled
/// once, and the assertion is an invariant again.
#[test]
fn atomic_collapses_the_mid_block_wart_and_the_assertion_holds() {
    let ir = mid_block_ir("\n( atomic 0 1 2 3 )");
    assert_eq!(
        check_ir(&ir, K).expect("pipeline"),
        Verdict::Holds { bound: K },
        "an atomic always_comb must not see `d` change mid-block"
    );
    let progress = check_progress(&ir, K).expect("pipeline");
    assert!(
        progress.assert_reached.is_some(),
        "vacuous: the assertion is never evaluated, so `!a` holds for free \
         ({progress})"
    );
}

/// Rules out "the trailer's mere presence flips it": `( atomic 0 1 )` is a
/// well-formed singleton set covering the assignment but not the `assert`,
/// and the verdict stays Violated: the flip needs positions 1 and 2 in
/// one run.
#[test]
fn an_atomic_set_that_misses_the_assert_does_not_flip_the_verdict() {
    let verdict = check_ir(&mid_block_ir("\n( atomic 0 1 )"), K).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "a singleton run is the plain micro-step (Always' with |A| = 1), so the \
         input may still change before the assert, got {verdict:?}"
    );
}

/// A glitch inside an atomic run is invisible outside it. Block 0 writes `x`
/// twice with no net effect (positions 1, 2); block 1 waits on any edge of
/// `x`. The atomic set covers only the two writes, leaving the `assert` at
/// position 3 outside the run; otherwise it would hold trivially before
/// block 1 could run.
///
/// `( init top.x 1'b0 )` is load-bearing: without it `x` starts unknown, so
/// the net write is a known-rail change (an edge like any other) and the
/// waiter wakes even under atomicity.
fn glitch_ir(atomic: &str) -> String {
    format!(
        "\
( block 0 ( initial ( ls ( := top.x 1'b1 ) ( := top.x 1'b0 ) ( assert ( === top.woke 1'b0 ) ) ) ) )
( block 1 ( always ( event ( ( edge top.x ) ) ( := top.woke 1'b1 ) ) ) )
( declared top.x[0] top.woke[0] )
( init top.x 1'b0 ) ( init top.woke 1'b0 ){atomic}"
    )
}

/// Without atomicity, the intermediate `x = 1` is a real state, so the
/// scheduler may run block 1 between the two writes, an interleaving BMC
/// finds.
#[test]
fn a_glitch_is_observable_when_the_writes_are_separate_transitions() {
    let verdict = check_ir(&glitch_ir(""), K).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "a process waiting on `x` must be able to observe the intermediate \
         `x = 1`, got {verdict:?}"
    );
}

/// Perturbation twin: with `( atomic 0 1 2 )`, the intermediate value is not
/// a state at all, so block 1's `trigger` never fires and `woke` stays low.
/// Non-vacuous: the assert outside the run is still evaluated.
#[test]
fn atomic_hides_the_glitch_from_a_process_waiting_on_x() {
    let ir = glitch_ir("\n( atomic 0 1 2 )");
    assert_eq!(
        check_ir(&ir, K).expect("pipeline"),
        Verdict::Holds { bound: K },
        "an intermediate value inside a run must not be observable outside it"
    );
    let progress = check_progress(&ir, K).expect("pipeline");
    assert!(
        progress.assert_reached.is_some(),
        "vacuous: the assertion outside the run is never evaluated ({progress})"
    );
}

// `( finish )`: the global halt

/// The `$finish` fixture, shaped after `testcases-loow/iverilog/cond_band.v`:
/// an `initial` asserts something true, takes a branch that halts, and then,
/// textually after the branch, asserts something false. That trailing
/// `( assert 0 )` is the `$display("FAILED")` banner a real simulator never
/// reaches. A free-running `always` alongside it keeps the model from running
/// out of work for reasons other than the halt, and pins that the halt reaches
/// a process that never executed a `( finish )` itself.
///
/// The branch is what makes the atomic twin below bite: the banner at position
/// 5 is reachable through the `else` arm, so the composed run really does have
/// a stage left after the halting one, rather than being cut short by the
/// flattener.
///
/// `halt` is the parameter: `( finish )` in the real case, `( noop )` in the
/// perturbation twin, both single positions, so the position numbering the
/// `( atomic … )` trailer indexes is the same either way.
fn finish_ir(halt: &str, atomic: &str) -> String {
    format!(
        "\
( block 0 ( initial ( ls ( assert 1 ) ( if 1 {halt} ( noop ) ) ( assert 0 ) ) ) )
( block 1 ( always ( event ( ( posedge top.clk ) ) ( := top.n ( ~ top.n ) ) ) ) )
( inputs top.clk[0] )
( declared top.n[0] ){atomic}"
    )
}

/// The halt stops the simulation, so the banner after it is never executed and
/// `a` is never raised. Non-vacuous twice over: `assert reached` is `Some`
/// (the `( assert 1 )` before the halt is evaluated), and the perturbation
/// below flips the verdict.
#[test]
fn finish_stops_the_model_before_the_trailing_assert() {
    let ir = finish_ir("( finish )", "");
    assert_eq!(
        check_ir(&ir, K).expect("pipeline"),
        Verdict::Holds { bound: K },
        "a statement textually after `( finish )` must never execute"
    );
    let progress = check_progress(&ir, K).expect("pipeline");
    assert!(
        progress.assert_reached.is_some(),
        "vacuous: nothing was asserted at all, so the Holds proves nothing ({progress})"
    );
}

/// Perturbation twin of [`finish_stops_the_model_before_the_trailing_assert`],
/// one statement apart: with the halt replaced by a `( noop )` the trailing
/// banner is reachable and `!a` is violated. This is what the tool did for
/// every `$finish` before the halt had a statement of its own.
#[test]
fn without_the_finish_the_trailing_assert_is_reached_and_violates() {
    let verdict = check_ir(&finish_ir("( noop )", ""), K).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "without a halt the banner after it is plain reachable code, got {verdict:?}"
    );
}

/// The halt must not swallow a failure that already happened: this asserts
/// `0` before finishing, and `a` is monotone, so the verdict stays Violated.
#[test]
fn a_failure_before_the_finish_still_violates() {
    let ir = "\
( block 0 ( initial ( ls ( assert 0 ) ( finish ) ) ) )
( inputs )
( declared top.x[0] )";
    let verdict = check_ir(ir, K).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "an assertion that failed before the halt must survive it, got {verdict:?}"
    );
}

/// The halt inside a composed atomic run: `( atomic 0 1 2 3 4 5 )` puts
/// the assert, the halt and the banner in one transition, so the halt has to
/// clear the run's own `live` gate stage-by-stage rather than only stopping
/// the next micro-step. Same fixture, same expected verdict.
#[test]
fn finish_ends_the_atomic_run_it_sits_in() {
    let ir = finish_ir("( finish )", "\n( atomic 0 1 2 3 4 5 )");
    assert_eq!(
        check_ir(&ir, K).expect("pipeline"),
        Verdict::Holds { bound: K },
        "a stage after the halting stage must contribute nothing"
    );
    let progress = check_progress(&ir, K).expect("pipeline");
    assert!(
        progress.assert_reached.is_some(),
        "vacuous: the run's first stage never evaluated its assert ({progress})"
    );
}

/// Perturbation twin of [`finish_ends_the_atomic_run_it_sits_in`]: without the
/// halt the same run reaches its third stage and the banner fires.
#[test]
fn without_the_finish_the_atomic_run_reaches_the_trailing_assert() {
    let verdict =
        check_ir(&finish_ir("( noop )", "\n( atomic 0 1 2 3 4 5 )"), K).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "the whole body in one run still executes all of it, got {verdict:?}"
    );
}

/// `assert(x === 0)` fails after `x = 1`, so `!a` is violated. Exercises the
/// blocking-assignment path and the `initial`/`finished` process kind
/// (the paper's semantics).
#[test]
fn always_false_assertion_is_violated() {
    let ir = "\
( block 0 ( initial ( ls ( := top.x 1'b1 ) ( assert ( === top.x 1'b0 ) ) ) ) )
( inputs )
( declared top.x[0] )";
    let verdict = check_ir(ir, K).expect("pipeline should reach a verdict");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "expected a counterexample, got {verdict:?}"
    );
}

// A constant `if` condition inside an atomic run

/// The corpus shape (`always3.1.5A`): `always if (1'b1) begin #1; x = ~x; end`
/// with the whole body atomic. The `if` has no `else`, and that missing arm is
/// a zero-delay path back to position 1, until the encoder notices the
/// condition is closed and cannot take it. `assertion` is the parameter.
fn constant_branch_ir(assertion: &str) -> String {
    format!(
        "\
( block 0 ( always ( if 1'b1 ( ls ( delay 1 ( noop ) ) ( := top.x ( ~ top.x ) ) ) ) ) )
( block 1 ( always_comb ( assert {assertion} ) ) )
( inputs )
( declared top.x[0] )
( init top.x 1'b0 )
( atomic 0 1 2 3 4 5 )"
    )
}

/// `x` starts at `1'b0` and is only ever complemented, so it is never x.
/// Expected: Holds, and the point of the test is that the model exists at
/// all, since this design used to be refused as a zero-delay loop.
#[test]
fn constant_true_branch_encodes_and_holds() {
    let ir = constant_branch_ir("( !== top.x 1'bx )");
    assert_eq!(
        check_ir(&ir, K).expect("pipeline"),
        Verdict::Holds { bound: K },
        "a constant `if` condition must not be refused as a divergence"
    );
    let progress = check_progress(&ir, K).expect("pipeline");
    assert!(
        progress.assert_reached.is_some(),
        "vacuous: the assertion was never evaluated ({progress})"
    );
}

/// Perturbation twin of [`constant_true_branch_encodes_and_holds`]: the
/// negated assertion must find its counterexample.
#[test]
fn constant_true_branch_violates_the_negated_assert() {
    let verdict = check_ir(&constant_branch_ir("( === top.x 1'bx )"), K).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "expected a counterexample, got {verdict:?}"
    );
}

/// The refusal survives where it is right: the same body with a variable
/// condition really is a zero-delay loop on the false arm.
#[test]
fn variable_branch_condition_is_still_refused() {
    let ir = "\
( block 0 ( always ( if top.c ( ls ( delay 1 ( noop ) ) ( := top.x ( ~ top.x ) ) ) ) ) )
( inputs top.c[0] )
( declared top.x[0] )
( atomic 0 1 2 3 4 5 )";
    let err = check_ir(ir, K).expect_err("a divergent design must be refused");
    let msg = err.to_string();
    assert!(msg.contains("does not terminate"), "{msg}");
    assert!(msg.contains("[1, 5]"), "{msg}");
}

// `( bundled … )`: rule ContAssign'

/// Two continuous assignments driven from one source, with a watcher
/// asserting they agree. `assign p = s; assign q = s;` is the smallest
/// design in which "fired simultaneously" is observable: the watcher is an
/// `always_comb` sensitive to both, so the scheduler may run it in between,
/// unless the two are one micro-step.
///
/// `( init )` on all three is load-bearing: without it `p` and `q` start
/// unknown, and `( === top.p top.q )` on two all-x words is true anyway, so
/// the initial state would say nothing.
fn bundled_ir(trailer: &str) -> String {
    format!(
        "\
( block 0 ( initial ( := top.s 1'b1 ) ) )
( block 1 ( assign top.p top.s ) )
( block 2 ( assign top.q top.s ) )
( block 3 ( always_comb ( assert ( === top.p top.q ) ) ) )
( declared top.s[0] top.p[0] top.q[0] )
( init top.s 1'b0 ) ( init top.p 1'b0 ) ( init top.q 1'b0 ){trailer}"
    )
}

/// Without the trailer the two assignments are separate micro-steps, so `p`
/// updates while `q` still holds the old value and the watcher can see it.
#[test]
fn separate_assignments_are_observable_half_updated() {
    let verdict = check_ir(&bundled_ir(""), K).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "two independent ContAssign firings must be interleavable, got {verdict:?}"
    );
}

/// Perturbation twin of [`separate_assignments_are_observable_half_updated`],
/// one trailer apart: under `( bundled 1 2 )` rule ContAssign' fires both in
/// one micro-step, so there is no state in which they disagree.
#[test]
fn a_bundled_set_is_never_observed_half_updated() {
    let ir = bundled_ir("\n( bundled 1 2 )");
    assert_eq!(
        check_ir(&ir, K).expect("pipeline"),
        Verdict::Holds { bound: K },
        "members of a bundled set must update in the same micro-step"
    );
    let progress = check_progress(&ir, K).expect("pipeline");
    assert!(
        progress.assert_reached.is_some(),
        "vacuous: the watcher never evaluates its assertion ({progress})"
    );
}

/// Rules out "the trailer's mere presence flips it": `( bundled 1 )` is a
/// well-formed singleton set, rule ContAssign' with `n = 1`, i.e. the plain
/// ContAssign rule, and the verdict stays Violated. The flip needs both
/// members in one set.
#[test]
fn a_singleton_bundled_set_does_not_flip_the_verdict() {
    let verdict = check_ir(&bundled_ir("\n( bundled 1 )"), K).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "a singleton set is the plain ContAssign rule, so `q` may still lag, \
         got {verdict:?}"
    );
}

// Jump-to-deadline (`--jump-to-deadline`, `TimeRule::JumpToDeadline`).
// The pair below is the whole claim: the same design, the same bound, the
// same property, one rule reaches the assertion and the other cannot.

/// A stimulus that does its work at `t = 85`. The assertion is deliberately
/// true, so `Holds` is the expected verdict under either rule and the
/// interesting number is `assert_reached`.
const LATE_ASSERT_IR: &str = "\
( block 0 ( initial ( delay 85 ( ls ( := top.r 1'b1 ) ( assert ( === top.r 1'b1 ) ) ) ) ) )
( inputs )
( declared top.r[1] )";

/// Under the printed rule, reaching `t = 85` costs 85 time micro-steps, so at
/// `k = 10` the assertion is never evaluated and the `Holds` is vacuous. This
/// is the state the six `TIME_BOUND`-capped corpus files were left in once the
/// bound stopped truncating them: reachable in principle, at no `k` a run will
/// finish.
#[test]
fn a_late_assertion_is_out_of_reach_under_the_increment_rule() {
    let verdict = check_ir(LATE_ASSERT_IR, K).expect("pipeline");
    assert_eq!(verdict, Verdict::Holds { bound: K });
    let progress = check_progress(LATE_ASSERT_IR, K).expect("pipeline");
    assert_eq!(
        progress.assert_reached, None,
        "85 increments cannot fit in {K} micro-steps ({progress})"
    );
}

/// Under jump-to-deadline the same wait is one transition, so the same
/// bound reaches the same assertion: a non-vacuous `Holds` where the rule
/// above gives a vacuous one.
#[test]
fn jump_to_deadline_reaches_a_late_assertion_at_the_same_bound() {
    let opts = JUMP;
    let verdict = check_ir_opts(LATE_ASSERT_IR, K, opts).expect("pipeline");
    assert_eq!(verdict, Verdict::Holds { bound: K });
    let progress = check_progress_opts(LATE_ASSERT_IR, K, opts).expect("pipeline");
    assert!(
        progress.assert_reached.is_some(),
        "the jump should reach t = 85 in one transition ({progress})"
    );
}

/// And the `Holds` above is a real one: negating the assertion at the same
/// bound produces a counterexample, so the jump did not simply make the model
/// dead in a new way.
#[test]
fn jump_to_deadline_still_falsifies() {
    let negated = LATE_ASSERT_IR.replace("( === top.r 1'b1 )", "( !== top.r 1'b1 )");
    let verdict = check_ir_opts(&negated, K, JUMP).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "expected the assertion at t = 85 to fail, got {verdict:?}"
    );
}

/// Two processes parked on different deadlines: `t` must land on the earlier
/// one and wake only that process, not skip it or wake both. `s` is written at
/// `t = 30` and `r` at `t = 40`, and the watcher asserts they are never both
/// set, which the design violates, but only once time has reached 40. A
/// counterexample is therefore proof that the jump visited 30 and then 40, in
/// that order, rather than jumping straight past the first deadline.
///
/// Its own bound, because the counterexample is 11 micro-steps and `K` is 10:
/// the jump costs time nothing but does not fold away the process steps on
/// either side of it.
#[test]
fn jump_to_deadline_lands_on_the_earliest_deadline_first() {
    const K: usize = 12;
    let ir = "\
( block 0 ( initial ( delay 40 ( := top.r 1'b1 ) ) ) )
( block 1 ( initial ( delay 30 ( := top.s 1'b1 ) ) ) )
( block 2 ( always_comb ( assert ( ! ( & ( === top.r 1'b1 ) ( === top.s 1'b1 ) ) ) ) ) )
( inputs )
( declared top.r[1] top.s[1] )";
    let verdict = check_ir_opts(ir, K, JUMP).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "both deadlines must be visited within {K} micro-steps, got {verdict:?}"
    );
}

/// A design with no `delay` at all: nothing is ever parked, so the fold has no
/// candidate and `t` self-loops under `sched = time` instead of climbing. The
/// relation must stay total, since nuXmv needs a successor for every state, and
/// the verdicts must not move, because a clocked design's behaviour does not
/// depend on `t` at all (`clk` is a free input, so a posedge costs no time
/// step). The `Holds`/`Violated` pair from the top of this file, re-run.
#[test]
fn jump_to_deadline_leaves_a_design_with_no_delays_alone() {
    assert_eq!(
        check_ir_opts(&flipflop_ir("( !== top.q 1'b1 )"), K, JUMP).expect("pipeline"),
        Verdict::Holds { bound: K }
    );
    let verdict = check_ir_opts(&flipflop_ir("( !== top.q 1'b0 )"), K, JUMP).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "expected the same counterexample the increment rule finds, got {verdict:?}"
    );
    // The one visible consequence, and the reason `Probe::TimeAdvanced` is
    // colour and never the health check: with nothing to jump to, `t` stays 0.
    let progress =
        check_progress_opts(&flipflop_ir("( !== top.q 1'b1 )"), K, JUMP).expect("pipeline");
    assert_eq!(progress.time_advanced, None);
    assert!(
        progress.assert_reached.is_some(),
        "the assertion must still be reached ({progress})"
    );
}

// The quiescent NBA fold. The failure mode is an omitted counterexample, so
// every test below is either a falsification or a falsification twin; a
// `Holds` on its own would prove nothing here.

/// The per-edge calibration design, at `( atomic … )` as `sv2vs
/// --simulator-order` emits it: a 4-bit counter and an assertion that fires at
/// the `n`-th posedge of a free-input clock. Nothing in it is expensive, the
/// only thing the bound has to buy is clock edges, so its minimum
/// counterexample depth is the per-edge cost, which is what the fold moves.
fn calibration_ir(n: &str) -> String {
    format!(
        "\
( block 0 ( always ( event ( ( posedge top.clk ) ) \
( if top.rst_n ( <= top.cnt ( + top.cnt 32'sb1 ) ) ) ) ) )
( block 1 ( always ( event ( ( posedge top.clk ) ) \
( if ( && top.rst_n ( == top.cnt 32'sb{n} ) ) ( assert 1'b0 ) ) ) ) )
( inputs top.clk[1] top.rst_n[1] )
( declared top.cnt[4] )
( init top.cnt 4'b0 )
( atomic 0 1 2 3 4 )
( atomic 1 1 2 3 4 )"
    )
}

fn depth(v: &Verdict) -> usize {
    match v {
        Verdict::Violated { trace } => trace.len() - 1,
        other => panic!("expected a counterexample, got {other:?}"),
    }
}

/// What the fold exists for: it reaches the same counterexample one
/// micro-step per settling region sooner. Two rungs, because a single one
/// cannot tell a constant saving from a per-edge one: under `( atomic … )`
/// the per-edge cost is `|{p sensitive}| + 1 = 3` and the fold removes the
/// `+ 1`, so the gap must grow by one per rung.
///
/// This is also the non-vacuity check for every other fold test: if `fuse_nba`
/// never fired, the two depths would be equal and this fails.
#[test]
fn the_quiescent_fold_removes_one_micro_step_per_clock_edge() {
    let k = 30;
    let mut gaps = Vec::new();
    for n in ["10", "11"] {
        let ir = calibration_ir(n);
        let plain = depth(&check_ir_opts(&ir, k, EncodeOptions::default()).expect("pipeline"));
        let fused = depth(&check_ir_opts(&ir, k, FUSE).expect("pipeline"));
        assert!(
            fused < plain,
            "rung {n}: the fold must not make the counterexample deeper ({fused} vs {plain})"
        );
        gaps.push((plain, fused, plain - fused));
    }
    assert_eq!(
        gaps[1].2,
        gaps[0].2 + 1,
        "the saving must be per edge, not a constant: {gaps:?}"
    );
}

/// The fold's own soundness hazard, as a design. `always @(q) q <= ~q` is
/// clocked by its own non-blocking assignment, so the commit the fold
/// absorbs is the thing that has to wake the process that fired: the one
/// place the fold has to override "`upd_v` does not re-wake the process that
/// fired in this micro-step".
///
/// The design counts its own oscillations and asserts it never reaches three,
/// which is false. Drop the override and the process parks for ever after its
/// first firing: the counterexample disappears and the model answers `HOLDS`,
/// verified by sabotage, and it is exactly the silent failure this was filed
/// against.
const SELF_CLOCKED_IR: &str = "\
( block 0 ( initial  ( := top.q 32'sb1 ) ) )
( block 1 ( always ( event ( top.q ) ( ls ( <= top.q ( ~ top.q ) ) \
( <= top.n ( + top.n 32'sb1 ) ) ) ) ) )
( block 2 ( always_comb ( assert ( !== top.n 4'b11 ) ) ) )
( inputs )
( declared top.q[1] top.n[4] )
( init top.q 1'b0 )
( init top.n 4'b0 )";

#[test]
fn a_process_clocked_by_its_own_nba_still_wakes_under_the_fold() {
    let k = 25;
    let plain = check_ir(SELF_CLOCKED_IR, k).expect("pipeline");
    let fused = check_ir_opts(SELF_CLOCKED_IR, k, FUSE).expect("pipeline");
    assert!(
        matches!(plain, Verdict::Violated { .. }),
        "control: the unfolded relation must reach the third oscillation, got {plain:?}"
    );
    assert!(
        matches!(fused, Verdict::Violated { .. }),
        "the fold must not lose the self-wake, got {fused:?}"
    );
    assert!(depth(&fused) < depth(&plain));
}

/// The ordinary `Holds`/`Violated` pair, re-run under the fold. Unlike
/// `--deterministic` the fold removes no run, the state it elides has exactly
/// one successor, so both halves must answer exactly as they do by default,
/// and the `Holds` must still be non-vacuous.
#[test]
fn the_quiescent_fold_moves_neither_half_of_a_verdict_pair() {
    assert_eq!(
        check_ir_opts(&flipflop_ir("( !== top.q 1'b1 )"), K, FUSE).expect("pipeline"),
        Verdict::Holds { bound: K }
    );
    let verdict = check_ir_opts(&flipflop_ir("( !== top.q 1'b0 )"), K, FUSE).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "expected the same counterexample the unfolded relation finds, got {verdict:?}"
    );
    let progress =
        check_progress_opts(&flipflop_ir("( !== top.q 1'b1 )"), K, FUSE).expect("pipeline");
    assert!(
        progress.assert_reached.is_some(),
        "the fold must not make the pass vacuous ({progress})"
    );
}

/// The side condition, as a design. `always_comb y = ~d` writes a variable
/// every time it fires, so `quiet_step` is false and the fold never applies,
/// which it must not, since a rail that moves at the step and at the commit
/// would be read once over the endpoints and could lose an edge. The design
/// mixes a blocking driver with a clocked `<=` so both halves are live, and
/// the assertion (a real invariant of the counter) must answer identically.
fn mixed_ir(assertion: &str) -> String {
    format!(
        "\
( block 0 ( always_ff ( event ( ( posedge top.clk ) ) ( <= top.cnt ( + top.cnt 2'b1 ) ) ) ) )
( block 1 ( always_comb ( := top.y ( ~ top.cnt ) ) ) )
( block 2 ( always_comb ( assert {assertion} ) ) )
( inputs top.clk[1] )
( declared top.cnt[2] top.y[2] )
( init top.cnt 2'b0 )"
    )
}

#[test]
fn a_step_that_writes_a_variable_is_not_folded() {
    assert_eq!(
        check_ir_opts(&mixed_ir("( !== top.cnt 2'b11 )"), K, FUSE).expect("pipeline"),
        check_ir(&mixed_ir("( !== top.cnt 2'b11 )"), K).expect("pipeline"),
    );
    for v in [
        check_ir(&mixed_ir("( === top.cnt 2'b11 )"), K).expect("pipeline"),
        check_ir_opts(&mixed_ir("( === top.cnt 2'b11 )"), K, FUSE).expect("pipeline"),
    ] {
        assert!(
            matches!(v, Verdict::Violated { .. }),
            "the perturbation must be falsified either way, got {v:?}"
        );
    }
}

// `x` and `z` are one value, or two

/// The split rail spelling, everything else left at the default.
const SPLIT: EncodeOptions = EncodeOptions {
    order: bmc_nuxmv::encode::SchedOrder::Free,
    divisors: bmc_nuxmv::encode::DivisorEncoding::BitTrick,
    time: TimeRule::Increment,
    fuse: Fusion::Off,
    comb_start: bmc_nuxmv::encode::CombStart::Free,
    xz: bmc_nuxmv::encode::XzMode::Split,
};

/// A two-line witness, as IR. `===` is always known, so `!(x === z)`
/// is a known truth value in both modes and the assertion is reached either
/// way, which is what makes this a falsification test rather than a `Holds`
/// that proves nothing: the wrong answer is that two different unknowns
/// compared equal.
fn xz_witness_ir(assertion: &str) -> String {
    format!(
        "\
( block 0 ( initial ( assert {assertion} ) ) )
( inputs )
( declared top.x[0] )"
    )
}

/// The defect, measured. 1800-2023 Table 11-11 gives `1'bx === 1'bz` as
/// `1'b0`; the merged rails give `1'b1`, because canonicality makes every
/// unknown bit the same code point.
#[test]
fn the_merged_rails_compare_x_and_z_equal_under_case_equality() {
    let ir = xz_witness_ir("( ! ( === 1'bx 1'bz ) )");
    let verdict = check_ir(&ir, K).expect("pipeline");
    assert!(
        matches!(verdict, Verdict::Violated { .. }),
        "the merge is what --split-xz is a flag over: it must still answer `1` here, got {verdict:?}"
    );
}

/// The same design under `--split-xz`: the LRM's answer, so the assertion
/// holds, and it is reached, which is the half a bounded pass needs.
#[test]
fn the_xz_split_compares_x_and_z_unequal_under_case_equality() {
    let ir = xz_witness_ir("( ! ( === 1'bx 1'bz ) )");
    assert_eq!(
        check_ir_opts(&ir, K, SPLIT).expect("pipeline"),
        Verdict::Holds { bound: K },
    );
    let progress = check_progress_opts(&ir, K, SPLIT).expect("pipeline");
    assert!(
        progress.assert_reached.is_some(),
        "vacuous: nothing was proved about the assertion ({progress})"
    );
}

/// The control, verbatim: everything about `===` except telling the two
/// unknowns apart is already right, and must stay right under both modes. A
/// split that answered `0` for `z === z` would pass the test above and be
/// just as wrong.
#[test]
fn every_other_case_equality_answer_is_unchanged_by_the_split() {
    let control = "( && ( && ( === 1'bx 1'bx ) ( === 1'bz 1'bz ) ) \
                   ( && ( !== 1'b0 1'bz ) ( !== 1'b1 1'bx ) ) )";
    for (label, opts) in [("merged", EncodeOptions::default()), ("split", SPLIT)] {
        let ir = xz_witness_ir(control);
        assert_eq!(
            check_ir_opts(&ir, K, opts).expect("pipeline"),
            Verdict::Holds { bound: K },
            "the control must hold under {label}"
        );
        let progress = check_progress_opts(&ir, K, opts).expect("pipeline");
        assert!(
            progress.assert_reached.is_some(),
            "vacuous under {label} ({progress})"
        );
    }
    // The perturbation: the same control negated must be falsified, so the
    // pass above is not an artefact of an unevaluated assertion.
    for (label, opts) in [("merged", EncodeOptions::default()), ("split", SPLIT)] {
        let ir = xz_witness_ir(&format!("( ! {control} )"));
        let verdict = check_ir_opts(&ir, K, opts).expect("pipeline");
        assert!(
            matches!(verdict, Verdict::Violated { .. }),
            "the negated control must fail under {label}, got {verdict:?}"
        );
    }
}

/// `case3.8D.v`'s shape, which is where the corpus meets this: §12.5.1 matches
/// a `case` label by exact bit match, sv2vs lowers that to `===`, so a `3'bx11`
/// arm absorbs a `3'bz11` selector under the merge and only under it.
#[test]
fn a_case_label_of_x_bits_stops_absorbing_a_z_selector_under_the_split() {
    // `if (sel === 3'bx11) assert(0) else assert(1)`, with `sel = 3'bz11`.
    let ir = "\
( block 0 ( initial ( ls ( := top.sel 3'bz11 ) \
( if ( === top.sel 3'bx11 ) ( assert 1'b0 ) ( assert 1'b1 ) ) ) ) )
( inputs )
( declared top.sel[3] )";
    let merged = check_ir(ir, K).expect("pipeline");
    assert!(
        matches!(merged, Verdict::Violated { .. }),
        "under the merge the `x` label absorbs the `z` selector, got {merged:?}"
    );
    assert_eq!(
        check_ir_opts(ir, K, SPLIT).expect("pipeline"),
        Verdict::Holds { bound: K },
        "under the split the selector takes the `else` arm, as 12.5.1 says"
    );
}

/// The rail spelling has to survive a store, not just an expression: `z`
/// assigned to a variable and read back must still compare `z`. This is the
/// half that would fail if the split were done only in `emit_expr` and the
/// leaf mask had been left in place.
#[test]
fn a_stored_z_is_still_a_z_when_it_is_read_back() {
    let ir = "\
( block 0 ( initial ( ls ( := top.v 4'bz1z0 ) \
( assert ( && ( === top.v 4'bz1z0 ) ( !== top.v 4'bx1x0 ) ) ) ) ) )
( inputs )
( declared top.v[4] )";
    assert_eq!(
        check_ir_opts(ir, K, SPLIT).expect("pipeline"),
        Verdict::Holds { bound: K },
    );
    let progress = check_progress_opts(ir, K, SPLIT).expect("pipeline");
    assert!(
        progress.assert_reached.is_some(),
        "vacuous: the store/read-back was never evaluated ({progress})"
    );
    // Under the merge the second conjunct is false, so the same design fails:
    // the pass above is about the spelling and not about the design.
    let merged = check_ir(ir, K).expect("pipeline");
    assert!(
        matches!(merged, Verdict::Violated { .. }),
        "under the merge `4'bz1z0 !== 4'bx1x0` is false, got {merged:?}"
    );
}

/// The two spellings of §11.8.2's sign fill, as the pair that discriminates
/// them. The fill bit is a value, and `concat` forwards it, so a replicated
/// fill extends a `z` sign bit to `z`; `-(sign_bit)` is arithmetic and 11.4.3
/// poisons the entire result word, so the same sign bit extends to `x`. sv2vs
/// emits the replication for exactly this reason, and only the split can see
/// the difference: under the merge both answers compare equal to `4'bzzzz`,
/// which is how the corpus's `extend.v` passed on the wrong value.
#[test]
fn the_replicated_sign_fill_carries_a_z_the_negated_one_poisons() {
    // `reg signed xs = 1'bz; reg [3:0] y = xs;`: 11.8.2 asks for `4'bzzzz`.
    let design = |fill: &str| {
        format!(
            "\
( block 0 ( initial ( ls ( := main.xs 1'bz ) ( := main.y {fill} ) \
( assert ( === main.y 4'bzzzz ) ) ) ) )
( inputs )
( declared main.y[4] main.xs[1] )"
        )
    };
    let bit = "( select 32'sb0 32'sb0 main.xs )";
    let replicated = design(&format!("( concat {bit} {bit} {bit} main.xs )"));
    let negated = design(&format!("( concat ( - ( concat 2'b00 {bit} ) ) main.xs )"));

    assert_eq!(
        check_ir_opts(&replicated, K, SPLIT).expect("pipeline"),
        Verdict::Holds { bound: K },
        "the replication forwards each bit as it stands, so the fill is `z`"
    );
    let progress = check_progress_opts(&replicated, K, SPLIT).expect("pipeline");
    assert!(
        progress.assert_reached.is_some(),
        "vacuous: the extension was never evaluated ({progress})"
    );
    let poisoned = check_ir_opts(&negated, K, SPLIT).expect("pipeline");
    assert!(
        matches!(poisoned, Verdict::Violated { .. }),
        "the negation poisons the fill to `x`, giving `4'bxxxz`, got {poisoned:?}"
    );

    // Under the merge the two are indistinguishable: the half that made this
    // a silent defect rather than a failing corpus row.
    for (label, ir) in [("replicated", &replicated), ("negated", &negated)] {
        assert_eq!(
            check_ir(ir, K).expect("pipeline"),
            Verdict::Holds { bound: K },
            "the merge cannot tell the {label} fill apart from the right answer"
        );
    }
}

/// An `x -> z` move is a value change, so a level-sensitive process must see
/// it (9.4.2). Under the merge there is nothing to see, the two are one value,
/// so this is a behaviour the split adds rather than corrects, and it is the
/// one place `$chg` had to stop comparing canonically.
#[test]
fn the_split_makes_x_to_z_a_triggering_change() {
    // `v` starts all-x; the `initial` drives it to `z` at t = 0, and the
    // level-sensitive block wakes and records that it ran.
    let ir = "\
( block 0 ( initial ( ls ( delay 1 ( := top.v 1'bz ) ) ) ) )
( block 1 ( always ( event ( top.v ) ( := top.woke 1'b1 ) ) ) )
( block 2 ( always_comb ( assert ( === top.woke 1'b0 ) ) ) )
( inputs )
( declared top.v[1] top.woke[1] )
( init top.woke 1'b0 )";
    let split = check_ir_opts(ir, 30, SPLIT).expect("pipeline");
    assert!(
        matches!(split, Verdict::Violated { .. }),
        "x → z is a change, so block 1 must wake and falsify the assertion, got {split:?}"
    );
    assert_eq!(
        check_ir_opts(ir, 30, EncodeOptions::default()).expect("pipeline"),
        Verdict::Holds { bound: 30 },
        "under the merge `v` never changes value, so nothing wakes"
    );
}
