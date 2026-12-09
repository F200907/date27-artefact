//! `EXT(comb-start)`: `always_comb`'s time-zero trigger (LRM 9.2.2.2), and that
//! the default is byte-identical to a model built without it. Spec for
//! `ext/comb_start.rs`.

use super::*;

#[test]
fn comb_start_free_is_byte_identical_to_the_default() {
    // The default is the encoder as it stood: not one character may move
    // until the option is asked for.
    let design = parse(COMB_FIRST_IR);
    let plain = encode(&design).expect("encodable");
    assert_eq!(
        plain,
        encode_opts(
            &design,
            EncodeOptions {
                comb_start: CombStart::Free,
                ..EncodeOptions::default()
            }
        )
        .expect("encodable")
    );
    assert!(!plain.contains("$started"), "{plain}");
    assert!(!plain.contains("comb_may_start"), "{plain}");
}

#[test]
fn comb_last_defers_the_trigger_until_every_procedure_has_started() {
    // LRM 9.2.2.2: "triggered once at time zero, after all initial and always
    // procedures have been started". p1 is the initial, p2 the always; p0 is
    // the always_comb and must wait for both.
    let smv = comb_last(&parse(COMB_FIRST_IR));
    assert_eq!(
        define_line(&smv, "comb_may_start"),
        "comb_may_start := (p1$started & p2$started);"
    );
    assert!(
        invar_section(&smv).contains("(sched = p0 -> comb_may_start)"),
        "{smv}"
    );
    // Monotone, and false in σ₀, "started" is a fact about the past.
    assert!(smv.contains("p1$started : boolean;"), "{smv}");
    assert!(smv.contains("p1$started = FALSE"), "{smv}");
    assert!(
        smv.contains("next(p1$started) := (p1$started | sched = p1);"),
        "{smv}"
    );
    // The always_comb itself carries no ghost: nothing waits for it.
    assert!(!smv.contains("p0$started"), "{smv}");
}

#[test]
fn comb_last_ignores_continuous_assigns() {
    // 9.2.2.2 says "initial and always procedures". A continuous assignment
    // is neither, so it is not something an always_comb waits for -- and a
    // design with nothing else must not gain the constraint at all.
    let smv = comb_last(&parse(
        "( block 0 ( always_comb ( := top.y top.w ) ) )
         ( block 1 ( assign top.w 1'b1 ) )
         ( inputs ) ( declared top.w[0] top.y[0] )",
    ));
    assert!(!smv.contains("comb_may_start"), "{smv}");
    assert!(!smv.contains("$started"), "{smv}");
}

#[test]
fn comb_last_is_vacuous_without_an_always_comb() {
    // Nothing on one side of the constraint => byte-identical to the default.
    let design = parse(THREE_PROC_IR);
    assert_eq!(comb_last(&design), encode(&design).expect("encodable"));
}

#[test]
fn comb_last_sorts_comb_actions_after_the_rest_under_source_order() {
    // The special case the two options need. Source order alone puts p0 (the
    // always_comb) first, so `sched = p1 -> !ready_below_1` would hold p1
    // while p0 is ready, and the start-order INVAR holds p0 until p1 has
    // started. Neither could fire. Grouping resolves it: `<_sigma` orders
    // within the groups, the start-order constraint decides which leads.
    let smv = encode_opts(
        &parse(COMB_FIRST_IR),
        EncodeOptions {
            order: SchedOrder::Source,
            comb_start: CombStart::AfterProceduresStarted,
            ..EncodeOptions::default()
        },
    )
    .expect("encodable");
    // Order is now p1, p2, p0 -- so the chain's first link is p1's readiness
    // and the always_comb sits last, guarded by everything above it.
    assert_eq!(
        define_line(&smv, "ready_below_0"),
        "ready_below_0 := FALSE;"
    );
    assert_eq!(
        define_line(&smv, "ready_below_1"),
        "ready_below_1 := (ready_below_0 | (p1$flag = ready));"
    );
    assert_eq!(
        define_line(&smv, "ready_below_2"),
        "ready_below_2 := (ready_below_1 | (p2$flag = ready));"
    );
    let invar = invar_section(&smv);
    assert!(invar.contains("(sched = p0 -> !ready_below_2)"), "{invar}");
    // Both constraints are present; the grouping does not replace either.
    assert!(invar.contains("(sched = p0 -> comb_may_start)"), "{invar}");
}
