//! The progress / vacuity probes, and one whole emitted module loaded into
//! nuXmv. Spec for `Probe` and, in the last test, for the module as a whole.

use super::*;

#[test]
fn the_progress_witness_is_declared_and_starts_unset() {
    let smv = encode(&Design::new()).expect("encodable");
    assert!(
        smv.contains("seen : boolean;"),
        "missing witness in:\n{smv}"
    );
    assert!(emit_init(&Design::new()).contains("seen = FALSE"));
}

#[test]
fn seen_rises_at_the_accumulators_sites_minus_its_condition_guard() {
    // The whole point of `seen`: same per-assert sites as `a`, same
    // monotone shape, but without the `!cond` guard, `a` records that an
    // assert failed, `seen` that one was evaluated. If the two ever drift
    // apart, the diagnostic stops answering the question it claims to.
    let smv = encode(&parse(LIVE_IR)).expect("encodable");
    let a = define_line(&smv, "next(a)");
    let seen = define_line(&smv, "next(seen)");
    // One site, at the assert's flattened position, guarded by the
    // scheduler picking that process.
    assert_eq!(seen, "next(seen) := (seen | ((sched = p0 & p0$pc = 3)));");
    assert!(
        a.contains("(sched = p0 & p0$pc = 3 & !"),
        "the accumulator must key on the same site: {a}"
    );
    // ... and only `a` looks at what the condition evaluated to.
    assert!(!seen.contains("top$q"), "{seen}");
    assert!(a.contains("top$q"), "{a}");
}

#[test]
fn a_design_with_no_assertions_can_never_raise_the_witness() {
    // `any_of(&[])`, an honest `no`, not a crash and not a stray `TRUE`.
    let smv = encode(&parse(
        "( block 0 ( assign top.w 1'b1 ) ) ( declared top.w[0] )",
    ))
    .expect("encodable");
    assert_eq!(
        define_line(&smv, "next(seen)"),
        "next(seen) := (seen | FALSE);"
    );
}

#[test]
fn a_probe_model_carries_only_its_own_property() {
    // `msat_check_invar_bmc` checks every INVARSPEC and the driver reads
    // one verdict out of the combined output, so a probe that shared a
    // model with `!a` (or with the other probe) would be unreadable.
    let design = parse(LIVE_IR);
    let reached = encode_probe(&design, Probe::AssertReached).expect("encodable");
    assert!(reached.contains("INVARSPEC !seen;"), "{reached}");
    assert!(!reached.contains("INVARSPEC !a;"), "{reached}");
    assert!(!reached.contains("INVARSPEC t = 0ud6_0;"), "{reached}");

    let time = encode_probe(&design, Probe::TimeAdvanced).expect("encodable");
    assert!(time.contains("INVARSPEC t = 0ud6_0;"), "{time}");
    assert!(!time.contains("INVARSPEC !a;"), "{time}");

    // Same transition system as the verdict's, so the probe is evidence
    // about this model: everything up to the property is identical.
    let verdict = encode(&design).expect("encodable");
    let upto = |m: &str| m.split("INVARSPEC").next().unwrap().to_string();
    assert_eq!(upto(&reached), upto(&verdict));
    assert_eq!(upto(&time), upto(&verdict));
}

#[test]
fn the_progress_probe_separates_a_real_bounded_proof_from_a_vacuous_one() {
    // Both designs below report `Holds` on `INVARSPEC !a`, and only one of
    // them means anything by it.
    if !crate::nuxmv::nuxmv_available() {
        eprintln!("skipping: nuXmv not on PATH");
        return;
    }
    use crate::nuxmv::{Verdict, run_bmc, run_probe};
    const K: usize = 10;

    // (a) The parked design: `!a` holds, vacuously, no witness for `!seen`.
    let dead = parse(DEAD_IR);
    assert_eq!(
        run_bmc(&encode(&dead).expect("encodable"), K).expect("nuXmv"),
        Verdict::Holds { bound: K },
        "the parked design must still pass the assertion property"
    );
    assert_eq!(
        run_probe(
            &encode_probe(&dead, Probe::AssertReached).expect("encodable"),
            K
        )
        .expect("nuXmv"),
        None,
        "a parked process never reaches its assertion; the probe must say so"
    );
    // Time advances anyway, quiescence looks the same dead or alive,
    // which is why `TimeAdvanced` is a separate probe.
    assert!(
        run_probe(
            &encode_probe(&dead, Probe::TimeAdvanced).expect("encodable"),
            K
        )
        .expect("nuXmv")
        .is_some(),
        "time advances even in the dead model; see Probe::TimeAdvanced"
    );

    // (b) The live twin, one token apart: the body runs, so the assertion
    // is reached, and, being reached, it fails.
    let live = parse(LIVE_IR);
    assert!(
        matches!(
            run_bmc(&encode(&live).expect("encodable"), K).expect("nuXmv"),
            Verdict::Violated { .. }
        ),
        "the live design's assertion must fail once it is reached"
    );
    assert!(
        run_probe(
            &encode_probe(&live, Probe::AssertReached).expect("encodable"),
            K
        )
        .expect("nuXmv")
        .is_some(),
        "the live design reaches its assertion"
    );
}

// --- a whole emitted module, in nuXmv -----------------------------------

#[test]
fn a_whole_emitted_module_loads_and_runs_in_nuxmv() {
    // A deliberately small design exercising all five `sched` actions.
    // Checked in both directions: a bounded pass on `INVARSPEC !a` proves
    // nothing alone (a dead model satisfies it too), so the same module
    // with an extra `INVARSPEC t = 0` probe must be falsified.
    let smv = encode(&parse(
        "( block 0 ( always_ff ( event ( ( posedge top.clk ) ) ( <= top.q 1'b0 ) ) ) )
             ( block 1 ( always_comb ( ls ( := top.n ( ~ top.q ) ) \
             ( assert ( !== top.q 1'b1 ) ) ) ) )
             ( block 2 ( assign top.w ( & top.q top.n ) ) )
             ( block 3 ( initial ( delay 1 ( := top.r 1'b1 ) ) ) )
             ( inputs top.clk[0] )
             ( declared top.q[0] top.n[0] top.w[0] top.r[0] )",
    ))
    .expect("encodable");

    if !crate::nuxmv::nuxmv_available() {
        eprintln!("skipping: nuXmv not on PATH");
        return;
    }
    // `q` is only ever x or 0, so the assertion never raises `a`.
    assert_eq!(
        crate::nuxmv::run_bmc(&smv, 10).expect("nuXmv"),
        crate::nuxmv::Verdict::Holds { bound: 10 },
        "the module must load and its property hold:\n{smv}"
    );
    // ... and the model is not quiescent.
    let probe = format!("{smv}INVARSPEC t = 0ud6_0;\n");
    match crate::nuxmv::run_bmc(&probe, 10).expect("nuXmv") {
        crate::nuxmv::Verdict::Violated { trace } => assert!(!trace.is_empty()),
        other => panic!("time never advances, the model is dead: {other:?}"),
    }
}
