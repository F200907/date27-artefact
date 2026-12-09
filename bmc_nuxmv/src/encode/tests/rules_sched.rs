//! The eligibility `INVAR`: one premise per rule, and the guarantee that some
//! action is always eligible so BMC never sees a deadlock state. Spec for the
//! `Slot::Eligible` arms the rules contribute.

use super::*;

// --- the scheduler's eligibility INVAR ----------------------------------

#[test]
fn eligibility_invar_carries_each_rules_premise() {
    // One clause per SOS rule: ContAssign/Always need a ready process
    // (the paper's semantics), NBA needs nothing ready ∧ `y ≠ ∅`, Time needs
    // nothing ready ∧ `y = ∅`, and the `zero_delay` rule forbids NBA/Time
    // while a 0-delay is due.
    let smv = encode(&parse(
        "( block 0 ( always_ff ( event ( ( posedge top.clk ) ) ( <= top.q 1'b0 ) ) ) )
             ( block 1 ( assign top.w top.q ) )
             ( inputs top.clk[0] ) ( declared top.q[0] top.w[0] )",
    ))
    .expect("encodable");
    let invar = invar_section(&smv);
    for i in 0..2 {
        assert!(
            invar.contains(&format!("(sched = p{i} -> p{i}$flag = ready)")),
            "{invar}"
        );
    }
    assert!(
        invar.contains("(sched = nba -> (!any_ready & nba_pending_any & !zero_delay_due))"),
        "{invar}"
    );
    assert!(
        invar.contains("(sched = zero_delay -> (!any_ready & zero_delay_due))"),
        "{invar}"
    );
    assert!(
        invar.contains("(sched = time -> (!any_ready & !nba_pending_any & !zero_delay_due))"),
        "{invar}"
    );

    // The three premises must mean what they say.
    let any_ready = define_line(&smv, "any_ready");
    assert!(any_ready.contains("(p0$flag = ready)") && any_ready.contains("(p1$flag = ready)"));
    let pending = define_line(&smv, "nba_pending_any");
    assert!(pending.contains("top$q$nba_pending") && pending.contains("top$w$nba_pending"));
    assert!(
        !pending.contains("top$clk$nba_pending"),
        "a free input has no queued write: {pending}"
    );
    let due = define_line(&smv, "zero_delay_due");
    for i in 0..2 {
        assert!(
            due.contains(&format!("(p{i}$flag = delayed & p{i}$deadline = t)")),
            "{due}"
        );
    }
}

#[test]
fn a_design_without_processes_still_has_an_eligible_action() {
    // The relation must be total or BMC hits a deadlock state: with no
    // process and no queued write, `time` is always eligible.
    let smv = encode(&Design::new()).expect("encodable");
    assert!(smv.contains("sched : {nba, zero_delay, time};"), "{smv}");
    assert!(define_line(&smv, "any_ready").contains("FALSE"));
    assert!(define_line(&smv, "nba_pending_any").contains("FALSE"));
    assert!(define_line(&smv, "zero_delay_due").contains("FALSE"));
}
