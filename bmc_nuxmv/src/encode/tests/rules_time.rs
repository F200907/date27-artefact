//! Rule Time: how `t` advances, and that it stutters at the design's bound
//! rather than deadlocking. Spec for `Model::rule_time`.

use super::*;

#[test]
fn time_advances_by_one_by_default() {
    // The literal rule is what `paper/` prints, so it is what an
    // unadorned `encode` emits; jump-to-deadline is opt-in.
    let smv = encode(&parse(TWO_DEADLINES_IR)).expect("encodable");
    let t = define_line(&smv, "t$new");
    assert!(
        t.contains("t + 0ud7_1"),
        "expected the literal time rule in:\n{t}"
    );
    assert!(!smv.contains("t$due0"), "the fold leaked into the default");
}
