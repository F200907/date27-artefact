//! `EXT(finish)`: `$finish` halting, and that a design which cannot halt carries
//! no halt gate at all. Spec for `ext/finish.rs`.

use super::*;

#[test]
fn finish_puts_every_process_in_finished_and_empties_the_nba_queue() {
    // The halt is global: a process that never executed a `( finish )`
    // itself, including a continuous assignment, which has no statements
    // to execute one from, still stops. With no process schedulable and
    // `y` empty, rule Time is all that is left, so `a` can never move again.
    let smv = encode(&halting_design()).expect("encodable");
    assert!(
        smv.contains("finishing := ((sched = p0 & p0$pc = 1));"),
        "the halt should fire exactly at the `( finish )` position:\n{smv}"
    );
    // `Prio::Halt`, so the halt arm is first in each `case`.
    for i in 0..3 {
        let flag = define_line(&smv, &format!("next(p{i}$flag)"));
        assert!(
            flag.contains("(case finishing : finished;"),
            "process {i} is not halted, or the halt does not outrank its \
                 wake arm:\n{flag}"
        );
    }
    for v in ["top$a", "top$b"] {
        let pending = define_line(&smv, &format!("{v}$nba_new_pending"));
        assert!(
            pending.contains("(case finishing : FALSE;"),
            "the halt should empty `y` for {v}:\n{pending}"
        );
    }
}

#[test]
fn a_design_that_cannot_halt_carries_no_halt_gate() {
    // `finishing` is dead weight in every `case` it appears in when no
    // `( finish )` exists, so it is not emitted at all.
    let smv = encode(&parse(
        "( block 0 ( initial ( noop ) ) ) ( declared top.a[0] )",
    ))
    .expect("encodable");
    assert!(
        !smv.contains("finishing"),
        "a design with no `( finish )` should not carry the gate:\n{smv}"
    );
}

#[test]
fn the_old_call_finish_spelling_is_refused() {
    // This once collapsed to a noop and the model asserted past the
    // end of the simulation. Silently re-lowering it would reinstate that
    // bug for any IR that predates the statement.
    let err = encode(&parse("( block 0 ( initial ( call finish ) ) )"))
        .expect_err("`( call finish )` is no longer a spelling of `$finish`");
    assert!(
        err.to_string().contains("( finish )"),
        "the error should point at the new spelling, got: {err}"
    );
}
