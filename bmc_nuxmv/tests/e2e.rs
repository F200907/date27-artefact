//! Whole-pipeline acceptance tests: `.sv` source -> IR -> SMV -> verdict.
//! `tests/pipeline.rs` only checks the IR parses; `tests/bmc.rs` starts from
//! hand-written IR. This is the only layer carrying real `.sv` source through
//! `sv2vs` to a nuXmv answer, against the single property `INVARSPEC !a` (the
//! failed-assertion accumulator), catching mismatches
//! between the emitter and [`encode`](bmc_nuxmv::encode).
//!
//! ## Every case is a pair: `Holds` alone proves nothing
//!
//! A dead or vacuous model satisfies every safety property, so every shape
//! below is checked twice, from fixtures differing by one token in the
//! assertion:
//!
//! | shape | holds | violated |
//! |---|---|---|
//! | blocking `=` in `initial` | `blocking_holds.sv` | `blocking_violated.sv` |
//! | continuous `assign` | `cont_assign_holds.sv` | `cont_assign_violated.sv` |
//! | non-blocking `<=` in `always_ff` | `nba_holds.sv` | `nba_violated.sv` |
//! | word arithmetic | `arith_holds.sv` | `arith_violated.sv` |
//! | multi-cycle shift register | `shiftreg_holds.sv` | `shiftreg_violated.sv` |
//! | mixed `=` and `<=` | `mixed_assign_holds.sv` | `mixed_assign_violated.sv` |
//! | `$random` free input | `random_holds.sv` | `random_violated.sv` |
//! | run-time index into a memory | `memsel_holds.sv` | `memsel_violated.sv` |
//! | reading past a memory's last entry | `memoob_holds.sv` | `memoob_violated.sv` |
//!
//! The shift register spans a sequence of cycles, not one transition; the
//! mixed-assign pair exercises the relaxed subset, beyond the paper's
//! NBA-only formal `S`.
//!
//! The violated half also asserts the counterexample reaches the predicted
//! state, stronger than `matches!(v, Violated { .. })`. Each `Holds` also
//! requires `assert_reached == Some`, catching a vacuous pass even without a
//! twin: [`a_parked_process_never_reaches_its_assertion`]'s `dead_parked.sv`
//! is the deliberate exception, with no twin at all.
//!
//! Fixtures are checked-in `.sv` files under `tests/sv/`, reproducible by
//! hand with `./sv2vs tests/sv/<case>.sv`.
//!
//! ## Skip policy
//!
//! nuXmv absent is a hard failure: it is the thing under test. `sv2vs`
//! absent also hard-fails by default, since this is the only layer carrying
//! real `.sv` input to a verdict; set `VS_ALLOW_SV2VS_SKIP=1` to skip for
//! Rust-only work.

use bmc_nuxmv::encode::{CombStart, EncodeOptions, SchedOrder};
use bmc_nuxmv::nuxmv::{
    Progress, TraceState, Verdict, check_ir, check_ir_ic3, check_ir_opts, check_progress,
    check_progress_opts, count_clock_cycles, nuxmv_available,
};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Crate-root-relative; the test CWD is the crate root.
const SV2VS: &str = "../sv2vs/build/sv2vs";
const FIXTURES: &str = "tests/sv";

/// Bound for the four single-transition shapes (deepest counterexample: 9
/// states). Per micro-step, not per clock cycle. Both twins of a pair are
/// always checked at the same bound, so a `Holds` is a claim about exactly
/// the depth its twin fails at. Multi-cycle shapes use their own larger
/// bounds; see [`K_SHIFTREG`], [`K_MIXED`].
const K: usize = 10;

/// Shortest counterexample is 17 states (four posedges).
const K_SHIFTREG: usize = 20;

/// Shortest counterexample is 11 states.
const K_MIXED: usize = 14;

/// Shortest counterexample is 16 states: three posedges, because the write and
/// the read-back are both non-blocking and the address has to repeat.
const K_DYNSEL: usize = 20;

/// Shortest counterexample is 37 states. Deeper than [`K_DYNSEL`] on the same
/// shape: a scalarized memory's write is one guarded assignment per entry, and
/// each costs a micro-step whether or not its guard fires.
const K_MEMSEL: usize = 40;

/// Shortest counterexample is 16 states: two posedges, the index stepping
/// past the last entry on the second.
const K_MEMOOB: usize = 20;

/// The bounded unrolling costs depth whether or not its copies execute: a
/// guard that does not fire still takes a micro-step, so a three-iteration
/// loop reaches its assertion at 40 and the sixteen-copy exhaustion guard at
/// 52. 60 clears both.
const K_BOUNDED_LOOP: usize = 60;

/// The native loop forms (`--loops`) on the same fixtures the bounded
/// unrolling uses. 20 iterations reach the design's own assertion at 65
/// micro-steps, so anything below 66 is a vacuous `Holds`: at k = 60,
/// the bound the unrolled twin uses, `assert reached=no`. 90 clears the
/// witness with margin. Not shrinkable to fit a faster run: the depth is the
/// design's, not the bound's.
const K_NATIVE_LOOP: usize = 90;

/// `true` if the suite should run; panics if nuXmv is missing, or if `sv2vs`
/// is missing without `VS_ALLOW_SV2VS_SKIP=1` set (see module docs).
fn pipeline_ready() -> bool {
    assert!(
        nuxmv_available(),
        "nuXmv not found (set $NUXMV or put it on PATH) — these are verdict \
         acceptance tests and must not pass without a model checker"
    );
    if !Path::new(SV2VS).exists() {
        let allowed = std::env::var("VS_ALLOW_SV2VS_SKIP").is_ok_and(|v| v != "0");
        assert!(
            allowed,
            "{SV2VS} not built — e2e pipeline tests would be SKIPPED, which is \
             false green on the only layer that exercises real .sv input. \
             Build it with (cd ../sv2vs && ./scripts/compile.sh), or set \
             VS_ALLOW_SV2VS_SKIP=1 to explicitly skip for Rust-only work."
        );
        eprintln!(
            "note: {SV2VS} not built — e2e pipeline tests SKIPPED (VS_ALLOW_SV2VS_SKIP=1 set). \
             Build it with (cd ../sv2vs && ./scripts/compile.sh) to exercise this layer."
        );
        return false;
    }
    true
}

/// Translate one fixture with `sv2vs`, passing `flags` before the file path,
/// and return its VS IR. A translator failure here is always a hard error,
/// never a skip: the fixtures are known-translatable.
fn translate_with_flags(case: &str, flags: &[&str]) -> String {
    let path: PathBuf = Path::new(FIXTURES).join(format!("{case}.sv"));
    assert!(path.exists(), "missing fixture {}", path.display());

    let out = Command::new(SV2VS)
        .args(flags)
        .arg(&path)
        .output()
        .unwrap_or_else(|e| panic!("failed to spawn {SV2VS} on {}: {e}", path.display()));

    assert!(
        out.status.success() && out.stderr.is_empty(),
        "sv2vs refused {} (status {:?}):\n{}",
        path.display(),
        out.status.code(),
        String::from_utf8_lossy(&out.stderr),
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// [`translate_with_flags`] with no extra flags.
fn translate(case: &str) -> String {
    translate_with_flags(case, &[])
}

/// Full pipeline for one fixture: `.sv` -> IR -> SMV -> verdict.
fn verdict_for(case: &str, k: usize) -> Verdict {
    verdict_for_with(case, k, &[])
}

/// [`verdict_for`] with extra translator flags, so the same fixture can be
/// carried to a verdict under two readings of the same source (`--loops`
/// against the bounded unrolling it replaces).
fn verdict_for_with(case: &str, k: usize, flags: &[&str]) -> Verdict {
    let ir = translate_with_flags(case, flags);
    check_ir(&ir, k).unwrap_or_else(|e| panic!("pipeline failed on {case}:\n{e}\n--- IR ---\n{ir}"))
}

/// [`assert_holds`] with extra translator flags. Keeps the non-vacuity check:
/// a native loop that never ran would `Holds` just as loudly as one that ran
/// every iteration, and only `assert reached` tells them apart.
fn assert_holds_with(case: &str, k: usize, flags: &[&str]) {
    assert_eq!(
        verdict_for_with(case, k, flags),
        Verdict::Holds { bound: k },
        "{case} {flags:?}: expected no assertion failure up to bound {k}"
    );
    let ir = translate_with_flags(case, flags);
    let progress = check_progress(&ir, k)
        .unwrap_or_else(|e| panic!("progress diagnostic failed on {case}:\n{e}"));
    assert!(
        progress.assert_reached.is_some(),
        "{case} {flags:?}: `Holds` at bound {k} is VACUOUS — no assertion is \
         ever evaluated within the bound ({progress})"
    );
}

/// [`assert_violated`] with extra translator flags.
fn assert_violated_with(case: &str, k: usize, flags: &[&str]) -> Vec<TraceState> {
    match verdict_for_with(case, k, flags) {
        Verdict::Violated { trace } => {
            assert!(!trace.is_empty(), "{case}: counterexample has no states");
            trace
        }
        other => panic!("{case} {flags:?}: expected a counterexample, got {other:?}"),
    }
}

/// Assert `INVARSPEC !a` survives to the bound, and that the assertion was
/// actually evaluated within it (a `Holds` without that is vacuous).
fn assert_holds(case: &str, k: usize) {
    assert_eq!(
        verdict_for(case, k),
        Verdict::Holds { bound: k },
        "{case}: expected no assertion failure up to bound {k}"
    );
    let progress = progress_for(case, k);
    assert!(
        progress.assert_reached.is_some(),
        "{case}: `Holds` at bound {k} is VACUOUS — no assertion is ever \
         evaluated within the bound ({progress})"
    );
}

/// The progress diagnostic for one fixture, at the verdict's bound.
fn progress_for(case: &str, k: usize) -> Progress {
    let ir = translate(case);
    check_progress(&ir, k)
        .unwrap_or_else(|e| panic!("progress diagnostic failed on {case}:\n{e}\n--- IR ---\n{ir}"))
}

/// Assert BMC found a counterexample, and hand back its trace for inspection.
fn assert_violated(case: &str, k: usize) -> Vec<TraceState> {
    match verdict_for(case, k) {
        Verdict::Violated { trace } => {
            assert!(!trace.is_empty(), "{case}: counterexample has no states");
            trace
        }
        other => panic!("{case}: expected a counterexample, got {other:?}"),
    }
}

/// Did any state in the trace assign `value` to `var`? nuXmv prints only
/// variables that changed per state, so this scans the whole trace.
fn trace_reaches(trace: &[TraceState], var: &str, value: &str) -> bool {
    trace
        .iter()
        .flat_map(|s| &s.assignments)
        .any(|(v, x)| v == var && x == value)
}

/// Panicking form of [`trace_reaches`] with a legible dump on failure.
fn assert_trace_reaches(case: &str, trace: &[TraceState], var: &str, value: &str) {
    assert!(
        trace_reaches(trace, var, value),
        "{case}: expected some trace state with `{var} = {value}`\n--- trace ---\n{}",
        render(trace),
    );
}

fn render(trace: &[TraceState]) -> String {
    trace
        .iter()
        .map(|s| {
            let body: String = s
                .assignments
                .iter()
                .map(|(v, x)| format!("      {v} = {x}\n"))
                .collect();
            format!("  -> State {} <-\n{body}", s.label)
        })
        .collect()
}

// 1. Blocking assignment in an `initial` block  (IR: `( := … )`)

/// `x = 1'b1; assert (x === 1'b1)`. The blocking assignment takes effect
/// immediately (no NBA slot), so the accumulator is never raised.
#[test]
fn blocking_assign_then_matching_assert_holds() {
    if !pipeline_ready() {
        return;
    }
    assert_holds("blocking_holds", K);
}

/// Perturbation twin of [`blocking_assign_then_matching_assert_holds`]:
/// asserting `x === 1'b0` instead. Must fail, with `x` reaching a known 1
/// and `a` raised.
#[test]
fn blocking_assign_then_contradictory_assert_is_violated() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated("blocking_violated", K);
    assert_trace_reaches("blocking_violated", &trace, "top$x$val", "0ud1_1");
    assert_trace_reaches("blocking_violated", &trace, "top$x$kwn", "0ud1_1");
    assert_trace_reaches("blocking_violated", &trace, "a", "TRUE");
}

// 2. Continuous assign  (IR: `( assign … )`)

/// `assign y = 1'b1;` with `initial assert (y !== 1'b0)`. `y` is only ever
/// x or the 1 the assign drives, never a known 0.
#[test]
fn continuous_assign_never_drives_y_low_holds() {
    if !pipeline_ready() {
        return;
    }
    assert_holds("cont_assign_holds", K);
}

/// Perturbation twin of [`continuous_assign_never_drives_y_low_holds`]:
/// asserting `y !== 1'b1`. Falsifying it requires the `( assign )` process to
/// have actually propagated 1 into `y`; while `y` is still x the assertion
/// passes.
#[test]
fn continuous_assign_propagating_high_violates_the_negated_assert() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated("cont_assign_violated", K);
    assert_trace_reaches("cont_assign_violated", &trace, "top$y$val", "0ud1_1");
    assert_trace_reaches("cont_assign_violated", &trace, "a", "TRUE");
}

// 3. Non-blocking assignment in `always_ff`  (IR: `( <= … )` under `( event )`)

/// `always_ff @(posedge clk) begin q <= 1'b1; assert (q !== 1'b0); end`.
/// `q` is only ever x or the 1 the flip-flop commits, never a known 0.
#[test]
fn flipflop_never_drives_q_low_holds() {
    if !pipeline_ready() {
        return;
    }
    assert_holds("nba_holds", K);
}

/// Perturbation twin of [`flipflop_never_drives_q_low_holds`]: falsifying
/// `q !== 1'b1` requires two posedges: the first only queues the NBA (`q`
/// still x), the second commits it to a known 1. The trace assertions pin
/// down the full posedge -> NBA queue -> commit -> re-trigger chain.
#[test]
fn flipflop_committing_q_high_violates_the_negated_assert() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated("nba_violated", K);
    // NBA slot pending, then committed to a known 1 ...
    assert_trace_reaches("nba_violated", &trace, "top$q$nba_pending", "TRUE");
    assert_trace_reaches("nba_violated", &trace, "top$q$val", "0ud1_1");
    assert_trace_reaches("nba_violated", &trace, "top$q$kwn", "0ud1_1");
    // ... which the second edge's assert then tripped over.
    assert_trace_reaches("nba_violated", &trace, "a", "TRUE");
    // Two posedges plus a commit cannot fit in fewer states.
    assert!(
        trace.len() >= 5,
        "nba_violated: counterexample of {} states is too short to contain two \
         posedges and an NBA commit\n--- trace ---\n{}",
        trace.len(),
        render(&trace),
    );
}

// 4. Multi-bit word arithmetic  (IR: `( + … )` on a 4-bit variable)

/// `n = 4'd3; n = n + 4'd1; assert (n === 4'd4)`. Exercises the dual-rail
/// encoding over a 4-bit word; the poison rule must not fire since every
/// operand bit is known.
#[test]
fn word_arithmetic_result_holds() {
    if !pipeline_ready() {
        return;
    }
    assert_holds("arith_holds", K);
}

/// Perturbation twin of [`word_arithmetic_result_holds`]: asserting the
/// pre-increment value `n === 4'd3`. Fails once `n + 1` is evaluated and
/// stored: the trace must show `n` passing through 3 then reaching 4.
#[test]
fn word_arithmetic_stale_assert_is_violated() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated("arith_violated", K);
    // all four bits known after the first blocking write ...
    assert_trace_reaches("arith_violated", &trace, "top$n$kwn", "0ud4_15");
    assert_trace_reaches("arith_violated", &trace, "top$n$val", "0ud4_3");
    // ... then `+ 1` really happened.
    assert_trace_reaches("arith_violated", &trace, "top$n$val", "0ud4_4");
    assert_trace_reaches("arith_violated", &trace, "a", "TRUE");
}

// 5. Multi-cycle shift register  (IR: `( <= … ( << … ) )` under `( event )`)

/// `sr` starts at `4'b0001` and shifts left each posedge, staying
/// one-hot-or-zero forever. `sr !== 4'd9` (two bits set) is a real invariant
/// across the whole 1 -> 2 -> 4 -> 8 -> 0 walk, not a single transition.
#[test]
fn shift_register_one_hot_invariant_holds() {
    if !pipeline_ready() {
        return;
    }
    assert_holds("shiftreg_holds", K_SHIFTREG);
}

/// Perturbation twin of [`shift_register_one_hot_invariant_holds`]: asserting
/// `sr !== 4'd8`, reached only on the fourth posedge. The trace assertions
/// walk the whole sequence, so a wrong shift amount or a skipped edge fails
/// here too.
#[test]
fn shift_register_reaching_the_fourth_position_is_violated() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated("shiftreg_violated", K_SHIFTREG);
    // the full walk, one commit per posedge ...
    for pos in ["0ud4_1", "0ud4_2", "0ud4_4", "0ud4_8"] {
        assert_trace_reaches("shiftreg_violated", &trace, "top$sr$val", pos);
    }
    // ... every bit known throughout (`initial` won the race against the
    // first edge) ...
    assert_trace_reaches("shiftreg_violated", &trace, "top$sr$kwn", "0ud4_15");
    assert_trace_reaches("shiftreg_violated", &trace, "a", "TRUE");
    // Four posedges plus commits cannot fit in fewer states.
    assert!(
        trace.len() >= 13,
        "shiftreg_violated: counterexample of {} states is too short to contain \
         four posedges and four NBA commits\n--- trace ---\n{}",
        trace.len(),
        render(&trace),
    );
}

/// `count_clock_cycles` against a real trace rather than a synthetic one;
/// its exact behaviour is pinned by unit tests in `src/nuxmv.rs`.
///
/// The bound is one-sided on purpose. Four left shifts need four `posedge`
/// events, but a `posedge` is not only `0 -> 1`: IEEE 1800 counts `0 -> x`
/// too, and this fixture's `clk` may be unknown, so a solver is free to
/// return a counterexample that walks `sr` through 1, 2, 4, 8 while
/// `clk$val` never leaves 0, and `count_clock_cycles` reads the value rail
/// and scores that witness below four. It is the approximation vs_bmc prints
/// as "~N clock cycles", and which counterexample comes back is the solver's
/// choice, not the design's. What no witness can do is manufacture a rising
/// edge that no shift needed, so the count is capped by the four shifts the
/// sibling test pins.
#[test]
fn shift_register_counterexample_reports_at_most_one_cycle_per_shift() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated("shiftreg_violated", K_SHIFTREG);
    let cycles = count_clock_cycles(&trace);
    assert!(
        cycles <= 4,
        "shiftreg_violated: {cycles} `clk` rising edges, but only four left \
         shifts (1 -> 2 -> 4 -> 8) are reachable\n--- trace ---\n{}",
        render(&trace),
    );
}

// 6. Mixed blocking/non-blocking in one block  (IR: `( := )` then `( <= )`)

/// `a = 4'd5; b <= a + 4'd1;` in one block. `b !== 4'd7` holds because the
/// blocking write is visible to the NBA's RHS, the relaxed subset beyond
/// the paper's NBA-only formal `S`.
#[test]
fn mixed_blocking_and_nba_in_one_block_holds() {
    if !pipeline_ready() {
        return;
    }
    assert_holds("mixed_assign_holds", K_MIXED);
}

/// Perturbation twin of [`mixed_blocking_and_nba_in_one_block_holds`]:
/// asserting `b !== 4'd6`. The middle trace assertion carries the claim:
/// the NBA slot for `b` must hold 6, only possible if `a + 1` was evaluated
/// against the just-landed blocking write.
#[test]
fn mixed_blocking_write_feeds_the_nba_and_violates_the_negated_assert() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated("mixed_assign_violated", K_MIXED);
    // blocking write lands, then NBA queues `5 + 1` (reads the new `a`) ...
    assert_trace_reaches("mixed_assign_violated", &trace, "top$a$val", "0ud4_5");
    assert_trace_reaches("mixed_assign_violated", &trace, "top$a$kwn", "0ud4_15");
    assert_trace_reaches("mixed_assign_violated", &trace, "top$b$nba_val", "0ud4_6");
    // ... the commit lands it in `b`, tripping the next edge's assert.
    assert_trace_reaches("mixed_assign_violated", &trace, "top$b$val", "0ud4_6");
    assert_trace_reaches("mixed_assign_violated", &trace, "top$b$kwn", "0ud4_15");
    assert_trace_reaches("mixed_assign_violated", &trace, "a", "TRUE");
}

// 7. The vacuous case itself: a design that holds because it is dead

/// `dead_parked.sv` waits on `@(posedge stuck)`, a variable no process ever
/// drives, so the process never leaves position 1. Its body would raise `a`
/// if it ever ran, so the `Holds` below is precisely the vacuous verdict.
///
/// Deliberately the one fixture with no perturbation twin: the point is
/// that the progress diagnostic catches this without one, which is also why
/// [`assert_holds`] cannot be used here.
#[test]
fn a_parked_process_never_reaches_its_assertion() {
    if !pipeline_ready() {
        return;
    }
    // Indistinguishable from a real proof on the verdict alone ...
    assert_eq!(
        verdict_for("dead_parked", K),
        Verdict::Holds { bound: K },
        "dead_parked: the parked process must never raise `a`"
    );
    // ... this is what tells them apart.
    let progress = progress_for("dead_parked", K);
    assert_eq!(
        progress.assert_reached, None,
        "dead_parked: a parked process cannot reach its assertion ({progress})"
    );
    // Time advances in the dead model too; `time_advanced` is colour,
    // `assert_reached` is the signal. Do not swap them.
    assert!(
        progress.time_advanced.is_some(),
        "dead_parked: a quiescent model still advances time ({progress})"
    );
}

// 7b. The opt-in unbounded path: every proof carries a witness
//
// Same three fixtures as above, asked the unbounded question. There is no `k`
// here: an IC3 answer is about every reachable state, so these pin the
// pairing, that a `Proved` never ships without a witness, and that the
// vacuous design is separated out rather than passing.

/// The unbounded verdict for one fixture. No bound: that is the point.
fn ic3_verdict_for(case: &str) -> Verdict {
    let ir = translate(case);
    check_ir_ic3(&ir, EncodeOptions::default())
        .unwrap_or_else(|e| panic!("IC3 pipeline failed on {case}:\n{e}\n--- IR ---\n{ir}"))
}

/// The pairing's good case: `!a` proved over every reachable state and the
/// assertion shown reachable, both unboundedly.
#[test]
fn ic3_proves_the_flipflop_invariant_with_a_reachability_witness() {
    if !pipeline_ready() {
        return;
    }
    match ic3_verdict_for("nba_holds") {
        Verdict::Proved { witness, .. } => assert!(
            witness > 0,
            "nba_holds: a `Proved` without a witness is the vacuous proof the witness exists to prevent"
        ),
        other => panic!("nba_holds: expected an unbounded proof, got {other:?}"),
    }
}

/// The row that the bounded probe structurally cannot produce.
///
/// On the default path `dead_parked` is `Holds` and only the `progress:` line
/// betrays it, and a bounded `assert reached=no` could always have been too
/// small a `k`. IC3 proves `!seen`, so no larger bound would help: the
/// design's assertion is dead code, and the verdict says so instead of passing.
#[test]
fn ic3_reports_the_parked_design_as_vacuous_rather_than_proved() {
    if !pipeline_ready() {
        return;
    }
    assert!(
        matches!(ic3_verdict_for("dead_parked"), Verdict::Vacuous { .. }),
        "dead_parked: an unreachable assertion must never be reported as a proof"
    );
}

/// A counterexample carries its own evidence, so the witness query never runs.
#[test]
fn ic3_still_refutes_the_negated_flipflop_assertion() {
    if !pipeline_ready() {
        return;
    }
    match ic3_verdict_for("nba_violated") {
        Verdict::Violated { trace } => assert!(
            trace_reaches(&trace, "a", "TRUE"),
            "nba_violated: counterexample must reach a failed assertion:\n{}",
            render(&trace)
        ),
        other => panic!("nba_violated: expected a refutation, got {other:?}"),
    }
}

// 8. `--simulator-order`'s emitted atomic counts against `Model::flatten`'s
//    own count (cross-check, no verdict; never runs nuXmv)
//
// `sv2vs --simulator-order` emits, per block, an `( atomic <label> 1 … n )`
// trailer with its own count `n` of flattened positions; `Model::flatten`
// computes the same count independently, so the rule is implemented twice
// and can drift. Only overcounting is loud today (`Model::build` rejects
// out-of-range); a short set is legal on purpose, so undercounting would
// pass silently.

/// One `( atomic <label> <pos>+ )` trailer line, as sv2vs emits it under
/// `--simulator-order`.
#[derive(Debug, Clone)]
struct AtomicLine {
    label: String,
    positions: Vec<usize>,
}

/// Every `( atomic … )` trailer line in `ir`, in emission order. Manual
/// parsing, since the format is simple enough that a regex dependency would
/// more machinery than it warrants.
fn atomic_lines(ir: &str) -> Vec<AtomicLine> {
    ir.lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("( atomic ")?;
            let rest = rest.strip_suffix(" )")?;
            let mut tokens = rest.split_whitespace();
            let label = tokens.next()?.to_string();
            let positions = tokens
                .map(|t| t.parse().expect("atomic position is a number"))
                .collect();
            Some(AtomicLine { label, positions })
        })
        .collect()
}

/// Render `label 1 2 … n` back into the exact `( atomic … )` line sv2vs
/// would have printed, so it can be matched against, and mutated in, the
/// IR verbatim.
fn atomic_line_text(label: &str, positions: &[usize]) -> String {
    let body = positions
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(" ");
    format!("( atomic {label} {body} )")
}

/// The cross-check for one fixture; see
/// [`simulator_order_atomic_counts_agree_with_flattening`] for the
/// two-direction argument. Goes through
/// [`bmc_nuxmv::encode::encode`], the crate's existing `pub` entry
/// point, rather than any new test-only API.
fn check_atomic_counts_agree(case: &str) {
    check_atomic_counts_agree_with(case, &[]);
}

/// [`check_atomic_counts_agree`] with extra translator flags: `--loops`
/// needs the same two-direction pin, because the native loop forms are the
/// one place sv2vs counts a position the encoder synthesises (the loop
/// exit, which is the `Skip` an else-less `if` also spends).
fn check_atomic_counts_agree_with(case: &str, extra: &[&str]) {
    let mut flags = vec!["--simulator-order"];
    flags.extend_from_slice(extra);
    let ir = translate_with_flags(case, &flags);
    let lines = atomic_lines(&ir);
    assert!(
        !lines.is_empty(),
        "{case}: `--simulator-order` produced no `( atomic … )` line at all"
    );

    // Direction 1, `n ≤ body_len`: the unmodified IR must encode
    // successfully, or sv2vs overcounted.
    let design = bmc_nuxmv::check(&ir).unwrap_or_else(|e| {
        panic!("{case}: failed to parse the IR sv2vs just emitted:\n{e:?}\n--- IR ---\n{ir}")
    });
    bmc_nuxmv::encode::encode(&design).unwrap_or_else(|e| {
        panic!(
            "{case}: encoder refused the IR sv2vs emitted under \
             `--simulator-order` — sv2vs overcounted a block's flattened \
             position count (or the design regressed some other way):\n{e}\n\
             --- IR ---\n{ir}"
        )
    });

    for line in &lines {
        let n = line.positions.len();

        // Every set under this flag is supposed to be the full-body run
        // 1..=n, which is what makes appending `n + 1` below a probe of `n`
        // itself.
        let expected: Vec<usize> = (1..=n).collect();
        assert_eq!(
            line.positions, expected,
            "{case}: `( atomic {} … )` is not the contiguous full-body run \
             1..={n} sv2vs is supposed to emit under --simulator-order: {:?}",
            line.label, line.positions
        );

        let orig_line = atomic_line_text(&line.label, &line.positions);
        assert!(
            ir.contains(&orig_line),
            "{case}: reconstructed `( atomic … )` line doesn't match the IR \
             byte-for-byte — sv2vs's emission format changed:\n  expected: {orig_line}\n\
             --- IR ---\n{ir}"
        );

        // Direction 2, `n ≥ body_len`: appending position `n + 1` and
        // re-encoding must now fail as out-of-range. If sv2vs had
        // undercounted, `n + 1` could still be in range and this would not
        // error.
        let mut mutated_positions = line.positions.clone();
        mutated_positions.push(n + 1);
        let mutated_line = atomic_line_text(&line.label, &mutated_positions);
        let mutated_ir = ir.replacen(&orig_line, &mutated_line, 1);

        let mutated_design = bmc_nuxmv::check(&mutated_ir).unwrap_or_else(|e| {
            panic!("{case}: mutated IR failed to parse:\n{e:?}\n--- mutated IR ---\n{mutated_ir}")
        });
        match bmc_nuxmv::encode::encode(&mutated_design) {
            Err(bmc_nuxmv::encode::EncodeError::Unsupported(msg))
                if msg.contains("out of range") && msg.contains(&format!("position {}", n + 1)) =>
            {
                // Confirms sv2vs's `n` equals `Model::flatten`'s `body_len`.
            }
            other => panic!(
                "{case}: appending position {} to `( atomic {} … )` (sv2vs's \
                 own emitted count `n = {n}`) should have made the encoder \
                 refuse it as out of range — that is what proves sv2vs's `n` \
                 did not *undercount* `Model::flatten`'s `body_len`.\n\
                 GENUINE MISMATCH if this ever fires: sv2vs's n = {n} for \
                 `( atomic {} … )`, but the encoder's flattened body_len is \
                 apparently >= {}.\nGot: {other:?}\n--- mutated IR ---\n{mutated_ir}",
                n + 1,
                line.label,
                line.label,
                n + 2,
            ),
        }
    }
}

/// Pins `n == body_len`, sv2vs's own flattened-position count under
/// `--simulator-order` against `Model::flatten`'s independent count, in
/// both directions at once (see [`check_atomic_counts_agree`]):
///
/// * `n ≤ body_len`: the emitted IR, unmodified, must `encode` successfully.
/// * `n ≥ body_len`: the same IR with position `n + 1` appended must fail
///   with the out-of-range diagnostic, naming `n + 1`.
///
/// Five fixtures named explicitly (not globbed, `sv2vs/tests/*.sv` grows
/// under separate work), one flattening rule apiece:
///
/// | fixture | shape | flattening rule it contributes |
/// |---|---|---|
/// | `blocking_holds.sv` | `initial`, 2 statements | plain `:=` then `assert`, no branch, no wait |
/// | `arith_holds.sv` | multi-statement block | three siblings under one `ls` (`:=`, `:=`, `assert`) |
/// | `nba_holds.sv` | `always_ff` | `event` contributes 1 position (`Wait`), then `<=`, `assert` |
/// | `cont_assign_holds.sv` | continuous `assign` | the `( assign … )` block gets no `( atomic … )` line (`Atomic` is refused on a `ContAssign`); its sibling `initial` block still gets one |
/// | `comb_if_atomic.sv` | `always_comb` + `if` | `if` = 1 position plus both arms, plus the synthesised trailing `wait` |
///
/// None of these five bodies diverges under the full-body atomic set, every
/// path ends at `Wait`/body-end/`assert`, so each case here is a pure
/// counting question. A design that does diverge (`always begin x = ~x;
/// end` with no reachable timing control) hits a different, already-handled
/// diagnostic (`does not terminate`) and has no fixture here.
#[test]
fn simulator_order_atomic_counts_agree_with_flattening() {
    if !pipeline_ready() {
        return;
    }
    for case in [
        "blocking_holds",
        "arith_holds",
        "nba_holds",
        "cont_assign_holds",
        "comb_if_atomic",
    ] {
        check_atomic_counts_agree(case);
    }
    // The native loop forms (`--loops`). Both bodies park on a `#1`, so the
    // full-body atomic set is a counting question here too and not a
    // divergence; see `native_loop_without_timing_control_cannot_be_atomic`
    // for the case where it is.
    for case in ["loop_native_atomic", "loop_native_for_atomic"] {
        check_atomic_counts_agree_with(case, &["--loops"]);
    }
}

// 9. `$random` as a per-call-site free input (IR: `( call random )`)
//
// The first shape whose value nuXmv itself picks, unconstrained but never x.
// If it mistranslated to a fixed constant, `random_holds` would be
// unaffected but `random_violated` would flip to a false `Holds`: the pair
// below is the regression test for that.

/// `r = $random; assert (r === r)`: trivially true at any value, so
/// `Holds` here says the design isn't vacuous, not that the property is
/// strong.
#[test]
fn random_read_compared_with_itself_holds() {
    if !pipeline_ready() {
        return;
    }
    assert_holds("random_holds", K);
}

/// Perturbation twin of [`random_read_compared_with_itself_holds`]: asserting
/// a fixed value against the free-input read. Must find a counterexample:
/// a `$random` collapsed to a constant never would.
#[test]
fn random_read_against_a_fixed_value_is_violated() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated("random_violated", K);
    assert_trace_reaches("random_violated", &trace, "a", "TRUE");
}

// 8. Run-time select bound  (IR: `( select <expr> ( + <expr> k ) … )`)

/// A four-entry memory written and read back at a free address. `q` ranges
/// over `{x, 6}` whichever entry the address names, so it is never a known 7.
#[test]
fn memory_at_a_run_time_address_never_reaches_the_wrong_value_holds() {
    if !pipeline_ready() {
        return;
    }
    assert_holds("dynsel_holds", K_DYNSEL);
}

/// Perturbation twin of
/// [`memory_at_a_run_time_address_never_reaches_the_wrong_value_holds`]:
/// asserting `q !== 4'd6`, the value actually written. Falsifying it needs the
/// write and the read to land on the same entry; the counterexample below
/// puts 6 in entry 1 (`mem = 0x0060`, the multiply-scaled position), so it is
/// evidence that the run-time bound addresses what it claims to.
#[test]
fn memory_read_back_through_the_same_run_time_address_is_violated() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated("dynsel_violated", K_DYNSEL);
    assert_trace_reaches("dynsel_violated", &trace, "top$q$val", "0ud4_6");
    assert_trace_reaches("dynsel_violated", &trace, "a", "TRUE");
}

// 8b. Run-time index into a scalarized memory: a mux tree on the
// index's bits rather than a `select`, because an unpacked array's entries are
// separate IR variables with no shared name to select out of.

/// The unpacked twin of
/// [`memory_at_a_run_time_address_never_reaches_the_wrong_value_holds`]:
/// `logic [3:0] mem [0:3]` rather than `logic [3:0][3:0] mem`, so the read is
/// a guarded tree over `mem.0 … mem.3` while the write stays one guarded
/// assignment per entry. `q` still ranges over `{x, 6}` only.
#[test]
fn scalarized_memory_at_a_run_time_address_never_reaches_the_wrong_value_holds() {
    if !pipeline_ready() {
        return;
    }
    assert_holds("memsel_holds", K_MEMSEL);
}

/// Perturbation twin of
/// [`scalarized_memory_at_a_run_time_address_never_reaches_the_wrong_value_holds`].
/// Reaching `q = 6` needs the guarded write and the read's tree to agree about
/// which entry an address names: the tree's leaf order against the write's
/// `== addr k`. Off by one and `q` would be stuck at x, holding vacuously.
#[test]
fn scalarized_memory_read_back_through_the_same_run_time_address_is_violated() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated("memsel_violated", K_MEMSEL);
    assert_trace_reaches("memsel_violated", &trace, "top$q$val", "0ud4_6");
    assert_trace_reaches("memsel_violated", &trace, "a", "TRUE");
}

/// Every entry holds 4'd6 and a two-bit counter cannot leave the array, so
/// the read is 4'd6 every cycle. The counter is state, not a port: a free
/// input starts x, and an x index reads all-x in range or out of it, which
/// would sink both halves of this pair for a reason that is not the one
/// under test.
#[test]
fn a_scalarized_memory_read_inside_the_array_is_never_unknown_holds() {
    if !pipeline_ready() {
        return;
    }
    assert_holds("memoob_holds", K_MEMOOB);
}

/// Perturbation twin of
/// [`a_scalarized_memory_read_inside_the_array_is_never_unknown_holds`]: one
/// more bit of counter, so the index steps past the last entry. The
/// conditional chain this lowering replaced fell through to a literal x when
/// no entry matched; the tree carries the same rule in the range guard around
/// it. The counterexample is that x arriving: `q` known 6 while the index is
/// 3, then `kwn = 0` once it is 4.
#[test]
fn a_scalarized_memory_read_past_the_last_entry_is_unknown_violated() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated("memoob_violated", K_MEMOOB);
    assert_trace_reaches("memoob_violated", &trace, "top$a$val", "0ud3_4");
    assert_trace_reaches("memoob_violated", &trace, "top$q$kwn", "0ud4_0");
    assert_trace_reaches("memoob_violated", &trace, "a", "TRUE");
}

// 9. The `**` head  (IR: `( ** <expr> <expr> )`)

/// The same source expression twice at two widths. LRM 1800-2023 11.4.10
/// makes the exponent self-determined, so `a ** b` takes its left operand's
/// width: 16 bits as a right-hand side (`15**10 = 0xac61`) and 4 bits inside a
/// concatenation (`= 1`). This is the pipeline's only check that the encoder
/// truncates at every square-and-multiply stage rather than once at the end:
/// the two answers are what tell those apart.
#[test]
fn power_at_two_widths_gives_the_two_lrm_answers_holds() {
    if !pipeline_ready() {
        return;
    }
    assert_holds("power_holds", K);
}

/// Perturbation twin of [`power_at_two_widths_gives_the_two_lrm_answers_holds`]:
/// the two expectations swapped. Falsifying it needs the widths to genuinely
/// differ, so the trace is evidence that the context-widened power really did
/// reach 0xac61 while the self-determined one did not.
#[test]
fn power_with_the_two_widths_expectations_swapped_is_violated() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated("power_violated", K);
    assert_trace_reaches("power_violated", &trace, "top$wide$val", "0ud16_44129");
    assert_trace_reaches("power_violated", &trace, "top$narrow$val", "0ud16_1");
    assert_trace_reaches("power_violated", &trace, "a", "TRUE");
}

// 10. Bounded unrolling of a run-time `for`: the pipeline's only
//     approximation, and the one set of fixtures whose point is that it is
//     loud.

/// A loop whose bound is a variable has no trip count to fold, so `sv2vs`
/// emits `boundedUnrollLimitVS` copies of the body each guarded by the loop's
/// own condition. Three of the sixteen fire. `Holds` here says two things at
/// once: the guards that fired computed the loop, and the thirteen that did
/// not changed nothing.
#[test]
fn bounded_unrolling_runs_a_run_time_loop_and_holds() {
    if !pipeline_ready() {
        return;
    }
    assert_holds("loop_runtime_holds", K_BOUNDED_LOOP);
}

/// Perturbation twin of [`bounded_unrolling_runs_a_run_time_loop_and_holds`]:
/// one more iteration than the loop performs. Falsifying it needs the guards
/// to have fired exactly three times, so the trace is evidence that the
/// unrolling ran the loop rather than that the assertion was unreachable.
#[test]
fn bounded_unrolling_with_one_iteration_too_many_expected_is_violated() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated("loop_runtime_violated", K_BOUNDED_LOOP);
    assert_trace_reaches("loop_runtime_violated", &trace, "top$count$val", "0ud8_3");
    assert_trace_reaches("loop_runtime_violated", &trace, "a", "TRUE");
}

/// The guard that keeps the approximation honest. This loop wants 20
/// iterations and gets 16 copies, so the unrolling is not the source's loop,
/// and the trailing `( if <bound> ( assert 1'b0 ) )` fires rather than letting
/// the design hold with `count` stuck at 16. Without this test the bounded
/// path would be indistinguishable from silently dropping iterations, which is
/// the one thing this pipeline does not do.
#[test]
fn bounded_unrolling_that_exhausts_its_copies_is_violated_not_silently_short() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated("loop_runtime_exhausted", K_BOUNDED_LOOP);
    // 16 guards fired, so the design's own assertion has not been reached
    // yet; what fired is the exhaustion guard, with `count` at the limit.
    assert_trace_reaches("loop_runtime_exhausted", &trace, "top$count$val", "0ud8_16");
    assert_trace_reaches("loop_runtime_exhausted", &trace, "a", "TRUE");
}

// 10b. Native loops (`--loops`): the same fixtures, without the
//      approximation. A back edge in the position graph has no copy count, so
//      there is no exhaustion assert to fire and no iteration to lose.

/// The headline of the native forms, and the exact fixture that made the
/// bounded unrolling loud: `loop_runtime_exhausted` wants 20 iterations and
/// the unrolling gives it 16, so by default the trailing
/// `( if <bound> ( assert 1'b0 ) )` fires and the verdict is `VIOLATED`.
/// Under `--loops` the same source is a genuine bounded proof: the loop runs
/// all 20 times and the design's own assertion (`count == 20`) is reached and
/// holds.
///
/// `assert reached` is what makes that a claim rather than a shrug: at
/// k = 60, the bound its unrolled twin uses, this same design `Holds`
/// vacuously, since 20 iterations need 65 micro-steps to reach the assertion.
#[test]
fn a_native_loop_runs_the_iterations_the_unrolling_ran_out_of() {
    if !pipeline_ready() {
        return;
    }
    // The approximation, for contrast: the exhaustion guard, not the design.
    assert_violated("loop_runtime_exhausted", K_BOUNDED_LOOP);
    // And the same source with no copy count at all.
    assert_holds_with("loop_runtime_exhausted", K_NATIVE_LOOP, &["--loops"]);
}

/// Perturbation twin. A `Holds` on a loop proves nothing on its own, since a
/// loop that silently ran zero times would hold just as well, so this asserts
/// a count the loop does not reach and requires the counterexample to show
/// the loop having actually iterated three times.
#[test]
fn a_native_loop_that_asserts_one_iteration_too_many_is_violated() {
    if !pipeline_ready() {
        return;
    }
    let trace = assert_violated_with("loop_runtime_violated", K_NATIVE_LOOP, &["--loops"]);
    assert_trace_reaches("loop_runtime_violated", &trace, "top$count$val", "0ud8_3");
    assert_trace_reaches("loop_runtime_violated", &trace, "a", "TRUE");
}

/// The native loop is also shallower than the unrolling it replaces, which
/// is the opposite of what a back edge sounds like it should cost: the
/// unrolling spends a micro-step on each of the sixteen guards whether or not
/// it fires, while the loop spends one per iteration it actually runs. Three
/// iterations reach the assertion at 14 micro-steps instead of 40.
#[test]
fn a_native_loop_reaches_its_assertion_sooner_than_the_unrolling() {
    if !pipeline_ready() {
        return;
    }
    let native = check_progress(
        &translate_with_flags("loop_runtime_holds", &["--loops"]),
        K_NATIVE_LOOP,
    )
    .expect("progress diagnostic")
    .assert_reached
    .expect("the assertion is reached");
    let unrolled = check_progress(&translate("loop_runtime_holds"), K_NATIVE_LOOP)
        .expect("progress diagnostic")
        .assert_reached
        .expect("the assertion is reached");
    assert!(
        native < unrolled,
        "native loop reached its assertion at {native} micro-steps, the \
         unrolling at {unrolled} — the guards that never fire should have \
         made the unrolling the deeper of the two"
    );
}

/// `--simulator-order` puts every position of a process into one
/// `( atomic … )` set, so a native loop whose body never parks would make
/// `step*_{l,A}` run the loop forever inside a single transition. That is
/// refused with a reason, not approximated by quietly dropping the back edge
/// from the set: the two readings disagree about whether another process can
/// be scheduled mid-loop, and only one of them is what the flag claims.
#[test]
fn a_native_loop_that_never_parks_cannot_be_atomic() {
    if !pipeline_ready() {
        return;
    }
    let ir = translate_with_flags("loop_runtime_holds", &["--simulator-order", "--loops"]);
    let design = bmc_nuxmv::check(&ir).expect("the IR parses");
    let err = bmc_nuxmv::encode::encode(&design)
        .err()
        .expect("a loop with no timing control cannot be one atomic run");
    let msg = err.to_string();
    assert!(
        msg.contains("does not terminate"),
        "expected the divergence refusal, got: {msg}"
    );
}

// --- always_comb's time-zero trigger, and its composition with the order -

/// [`EncodeOptions`] with the start-order constraint on, and optionally
/// source order.
fn comb_last_opts(source_order: bool) -> EncodeOptions {
    EncodeOptions {
        order: match source_order {
            true => SchedOrder::Source,
            false => SchedOrder::Free,
        },
        comb_start: CombStart::AfterProceduresStarted,
        ..EncodeOptions::default()
    }
}

#[test]
fn comb_last_composes_with_source_order_without_deadlocking() {
    // The regression this fixture exists for. `comb_last_startup.sv` puts the
    // always_comb at the lowest label, so source order fires it first and the
    // start-order constraint forbids exactly that. If the two were simply
    // ANDed, the state would have no eligible action at all, and a model whose
    // relation is not total answers HOLDS vacuously, which looks like success.
    //
    // So the assertion being reached is the whole test: it is the one
    // observation a deadlocked model cannot produce.
    if !pipeline_ready() {
        return;
    }
    let ir = translate_with_flags("comb_last_startup", &["--simulator-order"]);
    for source_order in [false, true] {
        let opts = comb_last_opts(source_order);
        let verdict = check_ir_opts(&ir, 20, opts)
            .unwrap_or_else(|e| panic!("pipeline failed (source_order={source_order}):\n{e}"));
        assert_eq!(
            verdict,
            Verdict::Holds { bound: 20 },
            "source_order={source_order}: always_comb must settle y before the \
             initial's #1 check"
        );
        let progress = check_progress_opts(&ir, 20, opts)
            .unwrap_or_else(|e| panic!("progress failed (source_order={source_order}):\n{e}"));
        assert!(
            progress.assert_reached.is_some(),
            "source_order={source_order}: HOLDS is VACUOUS — the model deadlocked \
             rather than proving anything ({progress})"
        );
    }
}
