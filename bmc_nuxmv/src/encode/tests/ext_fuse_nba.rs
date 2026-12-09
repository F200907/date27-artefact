//! `EXT(fuse)`: the quiescent NBA fold, and that it is absent by default. Spec
//! for `ext/fuse_nba.rs`.

use super::*;

// The mid-block free-input verdict claim (Violated -> Holds under
// `( atomic ... )`) lives in `tests/bmc.rs`, stated as a pair against the
// same design without the trailer. The tests above stay text-level, which
// is what a unit test of the emitter should assert.

/// The fold's guard has to restate rule NBA's own premise: those premises are
/// what make `nba` the only eligible action, so a guard that dropped one would
/// be folding a state that has other successors. Pinned as text, and paired
/// with the `Fusion::Off` half: the default model must not so much as mention
/// the fold.
#[test]
fn the_quiescent_fold_restates_rule_nbas_premise_and_is_absent_by_default() {
    let ir = "( block 0 ( always_ff ( event ( ( posedge top.clk ) ) \
                  ( <= top.q 1'b1 ) ) ) ) \
                  ( inputs top.clk[0] ) ( declared top.q[0] )";
    let d = parse(ir);

    let off = encode(&d).expect("encodable");
    for name in ["fuse_nba", "quiet_step", "any_ready_step", "top$q$step_val"] {
        assert!(!has_define(&off, name), "`{name}` leaked into the default");
    }

    let on = encode_opts(
        &d,
        EncodeOptions {
            fuse: Fusion::Quiescent,
            ..EncodeOptions::default()
        },
    )
    .expect("encodable");
    let guard = define_line(&on, "fuse_nba");
    for premise in [
        "sched_is_step",
        "quiet_step",
        "!any_ready_step",
        "nba_pending_step",
        "!zero_delay_due_step",
    ] {
        assert!(guard.contains(premise), "{premise} missing from:\n{guard}");
    }
    // The commit lands on the post-state and empties `y`, both keyed on
    // the step's slot rather than the current one, the commit reads the
    // queue the step just added to.
    assert!(define_line(&on, "top$q$new_val").contains("top$q$nba_step_val"));
    assert!(define_line(&on, "top$q$nba_new_pending").contains("fuse_nba : FALSE"));
    // The one override: the firing process is woken by the commit it
    // absorbed, keyed on the position the step leaves it at.
    let wake = define_line(&on, "p0$wake");
    assert!(wake.contains("fuse_nba"), "no fold arm in:\n{wake}");
    assert!(wake.contains("p0$base_pc"), "wrong keying in:\n{wake}");
}
