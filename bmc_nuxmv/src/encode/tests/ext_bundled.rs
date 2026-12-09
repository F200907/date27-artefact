//! `EXT(bundled)`: `( bundled ... )` sets and rule ContAssign' — one `sched`
//! value for the set, one shared guard for its members' writes, and the two
//! interaction refusals that make the simultaneous encoding exact. Spec for
//! `ext/bundled.rs` and the bundled half of `model/validate.rs`.

use super::*;

#[test]
fn a_bundled_set_replaces_its_members_sched_values() {
    // The set is the members' only firing route: no `p0`/`p1` survives, or
    // the encoding would admit a schedule moving one member alone.
    let smv = encode(&parse(&bundled_ir(" ( bundled 0 1 )"))).expect("encodable");
    let decl = smv
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("sched : "))
        .expect("a sched declaration");
    assert!(
        decl.starts_with("sched : {b0, nba, zero_delay, time};"),
        "{decl}"
    );
}

#[test]
fn bundled_members_write_under_one_shared_guard() {
    let smv = encode(&parse(&bundled_ir(" ( bundled 0 1 )"))).expect("encodable");
    for target in ["top$p$new_val", "top$q$new_val"] {
        let line = define_line(&smv, target);
        assert!(
            line.contains("sched = b0"),
            "{target} must land in the set's micro-step: {line}"
        );
    }
}

#[test]
fn a_bundled_set_is_eligible_when_any_member_is_ready() {
    let smv = encode(&parse(&bundled_ir(" ( bundled 0 1 )"))).expect("encodable");
    let invar = invar_section(&smv);
    assert!(
        invar.contains("(sched = b0 -> ((p0$flag = ready) | (p1$flag = ready)))"),
        "{invar}"
    );
    assert!(!invar.contains("sched = p0"), "{invar}");
    assert!(!invar.contains("sched = p1"), "{invar}");
}

#[test]
fn bundled_members_go_wait_update_together() {
    // Including a member that was already waiting: the rule applies its
    // `upd` too, which is a no-op because its reads have not changed.
    let smv = encode(&parse(&bundled_ir(" ( bundled 0 1 )"))).expect("encodable");
    for i in 0..2 {
        let line = define_line(&smv, &format!("p{i}$base_flag"));
        assert!(line.contains("sched = b0 : wait_update"), "{line}");
    }
}

#[test]
fn bundled_unknown_label_is_a_precise_error() {
    let err = Model::build(&parse(&bundled_ir(" ( bundled 0 9 )")))
        .err()
        .expect("no block carries label 9");
    let msg = err.to_string();
    assert!(msg.contains("names no block"), "{msg}");
    assert!(msg.contains('9'), "{msg}");
}

#[test]
fn bundled_on_a_procedural_block_is_rejected() {
    // `Bundled ⊆ 2^ContAssgn`: statement positions are `( atomic ... )`.
    let err = Model::build(&parse(
        "( block 0 ( always_comb ( := top.x top.c ) ) ) \
             ( inputs top.c[0] ) ( declared top.x[0] ) ( bundled 0 )",
    ))
    .err()
    .expect("an always_comb is not a continuous assignment");
    let msg = err.to_string();
    assert!(msg.contains("not a continuous assignment"), "{msg}");
}

#[test]
fn a_label_in_two_bundled_sets_is_rejected() {
    let err = Model::build(&parse(&bundled_ir(" ( bundled 0 1 ) ( bundled 1 )")))
        .err()
        .expect("the sets partition the continuous assignments");
    let msg = err.to_string();
    assert!(msg.contains("more than one"), "{msg}");
}

#[test]
fn bundled_members_driving_one_variable_are_rejected() {
    // paper ¶Bundled's single-driver requirement. Both writes would carry
    // the same guard, so one would be dropped silently.
    let err = Model::build(&parse(
        "( block 0 ( assign top.p top.s ) ) \
             ( block 1 ( assign top.p ( ~ top.s ) ) ) \
             ( inputs top.s[0] ) ( declared top.p[0] ) ( bundled 0 1 )",
    ))
    .err()
    .expect("two drivers of `top.p` in one set");
    let msg = err.to_string();
    assert!(msg.contains("both drive `top.p`"), "{msg}");
}

#[test]
fn a_bundled_member_reading_another_members_target_is_rejected() {
    // Rule ContAssign' chains σ₀ -> σ₁ -> ... over an enumeration the set does
    // not fix, and this design can tell two enumerations apart.
    let err = Model::build(&parse(
        "( block 0 ( assign top.p top.s ) ) \
             ( block 1 ( assign top.q top.p ) ) \
             ( inputs top.s[0] ) ( declared top.p[0] top.q[0] ) ( bundled 0 1 )",
    ))
    .err()
    .expect("block 1 reads what block 0 drives");
    let msg = err.to_string();
    assert!(msg.contains("reads `top.p`"), "{msg}");
    assert!(msg.contains("order"), "{msg}");
}

#[test]
fn a_bundled_member_may_read_its_own_target() {
    // Self-reading is the `upd_v` self-wake the plain ContAssign rule
    // already has, nothing about it depends on the set's order.
    assert!(
        Model::build(&parse(
            "( block 0 ( assign top.p ( ~ top.p ) ) ) \
                 ( declared top.p[0] ) ( bundled 0 )",
        ))
        .is_ok()
    );
}
