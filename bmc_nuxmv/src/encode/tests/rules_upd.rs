//! `upd_v`: the `trigger(ee, σ, σ')` edge predicate and the wake it drives,
//! including the invariant that a wake is keyed on the *resume* position rather
//! than on the `@(ee)`'s own. Spec for `Model::upd`.

use super::*;

// --- the `trigger` edge predicate ---------------------------------------

#[test]
fn a_derived_level_sensitivity_reuses_the_change_define() {
    // Synthesised level sensitivity on a bare name is exactly the `v$chg`
    // define, so `trigger` names it instead of inlining a second copy.
    let d = parse("( inputs top.c[0] ) ( declared top.y[0] )");
    let m = Model::build(&d).expect("encodable");
    assert_eq!(
        m.trigger(&Trig::Level("top.c".into()))
            .expect("triggerable"),
        "top$c$chg"
    );
    // An unknown name is an error, not a silently-dead sensitivity.
    assert!(m.trigger(&Trig::Level("top.nope".into())).is_err());
}

#[test]
fn edges_read_the_lsb_while_level_compares_the_whole_word() {
    // `trigger` is defined on `σ(e)_lsb` for the three edge kinds and on the
    // whole value for a level (background/main.tex); `edge` is the
    // disjunction of the two directions.
    let d = parse("( inputs top.c[4] ) ( declared top.y[0] )");
    let m = Model::build(&d).expect("encodable");
    let e = Expression::Var("top.c".into());
    let trig = |edge: &'static Edge| {
        m.trigger(&Trig::Item { edge, expr: &e })
            .expect("triggerable")
    };
    let (pos, neg, both, level) = (
        trig(&Edge::Pos),
        trig(&Edge::Neg),
        trig(&Edge::Both),
        trig(&Edge::Level),
    );
    assert!(pos.contains("[0:0]") && neg.contains("[0:0]"));
    assert_eq!(both, format!("({pos} | {neg})"));
    assert!(
        !level.contains("[0:0]"),
        "a level sensitivity compares the whole word: {level}"
    );
    assert!(
        level.contains("top$c$val") && level.contains("top$c$new_val"),
        "a level compares σ against σ': {level}"
    );
}

#[test]
fn trigger_matches_the_edge_truth_table_in_nuxmv() {
    // Ground truth for `trigger(ee, σ, σ')` (background/main.tex). The
    // x-cases: 0->x counts as a posedge, and so does x->1; 0->0 and x->x
    // count as neither.
    assert_nuxmv_holds(&trigger_table_model(None));
}

#[test]
fn every_trigger_truth_table_row_is_reachable() {
    // Perturbation twin of the test above: each row is an implication, so
    // an unsatisfiable premise would pass for free. Flipping one row's
    // expected answer must falsify the model, for every row.
    if !crate::nuxmv::nuxmv_available() {
        eprintln!("skipping: nuXmv not on PATH");
        return;
    }
    for old in ['0', '1', 'x'] {
        for new in ['0', '1', 'x'] {
            let model = trigger_table_model(Some((old, new)));
            match crate::nuxmv::run_bmc(&model, 0) {
                Ok(crate::nuxmv::Verdict::Violated { .. }) => {}
                other => {
                    panic!("row {old}->{new} is vacuous or mis-stated, got {other:?}")
                }
            }
        }
    }
}

// --- the wake-keying invariant ------------------------------------------

#[test]
fn a_parked_process_wakes_on_its_resume_position() {
    // `always begin y = 1'b1; @(posedge clk) y = 1'b0; end` flattens to
    //   1: y = 1'b1   2: @(posedge clk)   3: y = 1'b0
    // Firing the wait at 2 parks the process in `waiting_{3, ee}` and
    // already moves `p0$pc` to 3, the paper's waiting status carries the
    // resume position. So the wake arm must be keyed on 3:
    // keying on the wait's own position (2) can never hold while the
    // process is parked, leaving the whole model dead under `INVARSPEC !a`.
    let smv = encode(&parse(
        "( block 0 ( always ( ls ( := top.y 1'b1 ) \
             ( event ( ( posedge top.clk ) ) ( := top.y 1'b0 ) ) ) ) )
             ( inputs top.clk[0] ) ( declared top.y[0] )",
    ))
    .expect("encodable");

    let wake = define_line(&smv, "p0$wake");
    assert!(
        wake.contains("p0$pc = 3 :"),
        "the wake arm must key on the resume position: {wake}"
    );
    assert!(
        !wake.contains("p0$pc = 2 :"),
        "keying on the wait's own position is the dead-model bug: {wake}"
    );
    // The other half of the invariant: firing the wait does move the pc to
    // that resume position and parks the process there.
    let pc = define_line(&smv, "next(p0$pc)");
    assert!(pc.contains("p0$pc = 2 : 3;"), "{pc}");
    let flag = define_line(&smv, "p0$base_flag");
    assert!(flag.contains("p0$pc = 2 : wait_event;"), "{flag}");
    // And a process is never woken by its own micro-step (`upd_v`'s
    // exception for the Always process that just fired).
    assert!(wake.contains("sched != p0"), "{wake}");
}
