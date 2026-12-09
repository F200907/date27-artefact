//! The priority order `<_σ`: empty by default, source order under
//! `--deterministic`, as a prefix chain over eligibility rather than existence.
//! Spec for `Model::order`.

use super::*;

/// `<_σ` is the only field these tests vary; everything else stays at the
/// configuration the paper is written against.
fn at_order(order: SchedOrder) -> EncodeOptions {
    EncodeOptions {
        order,
        ..EncodeOptions::default()
    }
}

#[test]
fn the_free_order_emits_no_priority_clause() {
    // The default is the encoder as it stood: `<_σ = ∅` makes the
    // premise vacuous, so not one character of the model may change.
    let design = parse(THREE_PROC_IR);
    let free = encode(&design).expect("encodable");
    assert_eq!(
        free,
        encode_opts(&design, at_order(SchedOrder::Free)).expect("encodable")
    );
    assert!(!free.contains("ready_below"), "{free}");
}

#[test]
fn source_order_forbids_each_action_while_an_earlier_one_is_ready() {
    // The paper's premise `∀ l' ≠ l . l' ≮_σ l` at the source-order
    // instantiation: process index is source order, so `p_k` may fire only
    // when no `p_j`, `j < k`, is ready.
    let smv = encode_opts(&parse(THREE_PROC_IR), at_order(SchedOrder::Source)).expect("encodable");
    let invar = invar_section(&smv);
    assert!(!invar.contains("sched = p0 -> !ready_below"), "{invar}");
    for k in 1..3 {
        assert!(
            invar.contains(&format!("(sched = p{k} -> !ready_below_{k})")),
            "{invar}"
        );
    }
    // A prefix chain, so O(|P|) text: each link adds exactly its
    // predecessor's eligibility, not its existence.
    assert_eq!(
        define_line(&smv, "ready_below_0"),
        "ready_below_0 := FALSE;"
    );
    assert_eq!(
        define_line(&smv, "ready_below_1"),
        "ready_below_1 := (ready_below_0 | (p0$flag = ready));"
    );
    assert_eq!(
        define_line(&smv, "ready_below_2"),
        "ready_below_2 := (ready_below_1 | (p1$flag = ready));"
    );
    // The order refines eligibility, it does not replace it.
    assert!(invar.contains("(sched = p2 -> p2$flag = ready)"), "{invar}");
    // The three non-process actions are not in the order: they already
    // require `!any_ready`.
    for a in ["nba", "zero_delay", "time"] {
        assert!(
            !invar.contains(&format!("sched = {a} -> !ready_below")),
            "{invar}"
        );
    }
}

#[test]
fn a_bundled_set_is_one_action_at_its_lowest_member() {
    // The set fires as one micro-step, so its members' internal order
    // is not a schedule choice, the set takes one slot in `<_σ`, at its
    // minimum label, and its members take none.
    let smv = encode_opts(
        &parse(
            "( block 0 ( assign top.p top.i ) )
                 ( block 1 ( assign top.q top.i ) )
                 ( block 2 ( initial ( := top.r 1'b1 ) ) )
                 ( inputs top.i[0] ) ( declared top.p[0] top.q[0] top.r[0] )
                 ( bundled 0 1 )",
        ),
        at_order(SchedOrder::Source),
    )
    .expect("encodable");
    let invar = invar_section(&smv);
    // b0 owns position 0 (its lowest member), so p2 is the only action
    // with anything below it, and what is below it is the whole set.
    assert!(!invar.contains("sched = b0 -> !ready_below"), "{invar}");
    assert!(invar.contains("(sched = p2 -> !ready_below_1)"), "{invar}");
    assert_eq!(
        define_line(&smv, "ready_below_1"),
        "ready_below_1 := (ready_below_0 | ((p0$flag = ready) | (p1$flag = ready)));"
    );
    assert!(!smv.contains("ready_below_2"), "{smv}");
}

#[test]
fn a_probe_carries_the_same_order_as_the_verdict() {
    // The probe must query the transition system the verdict came from
    // (see `Probe`), and `<_σ` is part of it.
    let design = parse(THREE_PROC_IR);
    let probe = encode_probe_opts(&design, Probe::AssertReached, at_order(SchedOrder::Source))
        .expect("encodable");
    assert!(probe.contains("(sched = p1 -> !ready_below_1)"), "{probe}");
    assert_eq!(
        invar_section(&probe),
        invar_section(&encode_opts(&design, at_order(SchedOrder::Source)).expect("encodable"))
    );
    assert!(
        !encode_probe(&design, Probe::AssertReached)
            .expect("encodable")
            .contains("ready_below"),
    );
}
