//! `EXT(jump-to-deadline)`: advancing `t` to the earliest pending deadline, and
//! that it changes nothing but the time advance. Spec for
//! `ext/jump_to_deadline.rs`.

use super::*;

#[test]
fn jump_to_deadline_advances_to_the_earliest_deadline() {
    // `t' = min{d : status(p) = delay_{i,d}}` as a prefix fold seeded with
    // the design's time bound, so the text is O(|P|).
    let smv = encode_opts(
        &parse(TWO_DEADLINES_IR),
        EncodeOptions {
            time: TimeRule::JumpToDeadline,
            ..EncodeOptions::default()
        },
    )
    .expect("encodable");
    assert!(
        !define_line(&smv, "t$new").contains("t + 0ud7_1"),
        "the literal rule survived:\n{smv}"
    );
    // Seeded with the bound, not with a wider `+inf`: a deadline past the
    // bound must lose every comparison, so `t` saturates exactly as the
    // increment rule does and `t$new` stays inside `t`'s own domain.
    assert_eq!(define_line(&smv, "t$due0").trim(), "t$due0 := 0ud7_40;");
    for i in 0..2 {
        let due = define_line(&smv, &format!("t$due{}", i + 1));
        assert!(
            due.contains(&format!("p{i}$flag = delayed & p{i}$deadline < t$due{i}")),
            "expected a min-fold step for p{i} in:\n{due}"
        );
    }
    // Guarded on something being delayed: with nothing parked there is
    // no deadline to jump to, and handing back the seed would race `t`
    // past deadlines a later event-wake has yet to schedule.
    let t = define_line(&smv, "t$new");
    assert!(
        t.contains("sched = time & t$delayed_any : t$due2"),
        "expected the guarded jump in:\n{t}"
    );
    let any = define_line(&smv, "t$delayed_any");
    assert!(
        any.contains("p0$flag = delayed") && any.contains("p1$flag = delayed"),
        "{any}"
    );
}

#[test]
fn the_deadline_fold_names_only_processes_that_can_park() {
    // `delayed` is reachable only from an `Instr::Delay`, so a continuous
    // assign (which moves ready <-> wait_update) and an `always @(...)`
    // (which parks `wait_event`) can never be candidates. Their
    // comparisons are live 10-bit arithmetic against a `p$deadline` pinned
    // at 0 that nuXmv does not fold away, and leaving them in is the
    // difference between a verdict and a timeout on `memassign.v`.
    let smv = encode_opts(
        &parse(
            "( block 0 ( assign top.w top.r ) )\n\
                 ( block 1 ( always ( event ( ( posedge top.clk ) ) ( := top.q top.r ) ) ) )\n\
                 ( block 2 ( initial ( delay 30 ( := top.r 1'b1 ) ) ) )\n\
                 ( inputs top.clk[0] )\n\
                 ( declared top.r[1] top.q[1] top.w[1] )\n",
        ),
        EncodeOptions {
            time: TimeRule::JumpToDeadline,
            ..EncodeOptions::default()
        },
    )
    .expect("encodable");
    // One fold step, for p2: the only block with a `delay` in it.
    assert!(
        define_line(&smv, "t$due1").contains("p2$flag = delayed"),
        "{smv}"
    );
    assert!(
        !smv.contains("t$due2"),
        "the fold named an unparkable process:\n{smv}"
    );
    assert_eq!(
        define_line(&smv, "t$delayed_any").trim(),
        "t$delayed_any := ((p2$flag = delayed));"
    );
}

#[test]
fn jump_to_deadline_changes_only_the_time_advance() {
    // The rules differ in which values of `t` get a state of their own and
    // in nothing else: same VAR, same INIT, same wake condition
    // (`p$deadline = t$new`), same eligibility premise for rule Time. So
    // the two models must be identical outside the `t$new` DEFINE and the
    // fold that feeds it.
    let design = parse(TWO_DEADLINES_IR);
    let base = encode(&design).expect("encodable");
    let jump = encode_opts(
        &design,
        EncodeOptions {
            time: TimeRule::JumpToDeadline,
            ..EncodeOptions::default()
        },
    )
    .expect("encodable");
    // `t$new`'s `case` spans lines, so drop the whole statement rather than
    // the head line, which would leave its arms behind to compare.
    let strip = |smv: &str| -> Vec<String> {
        let mut kept = Vec::new();
        let mut depth = 0isize;
        let mut dropping = false;
        for l in smv.lines() {
            dropping |= depth == 0 && l.trim_start().starts_with("t$");
            depth += case_depth(l);
            match dropping {
                true => dropping = depth != 0,
                false => kept.push(l.to_string()),
            }
        }
        kept
    };
    assert_eq!(strip(&base), strip(&jump));
}
