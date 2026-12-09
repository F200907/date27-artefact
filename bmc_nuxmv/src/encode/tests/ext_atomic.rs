//! `EXT(atomic)`: resolving, validating and bounding `( atomic ... )`, then the
//! composed `step*_{l,A}` transition itself — the `DEFINE` graph indexed by
//! position, its φs, its exits and its budget. Spec for `ext/atomic.rs`,
//! `encode/atomic.rs` and the atomic half of `model/validate.rs`.

use super::*;

#[test]
fn atomic_unknown_label_is_a_precise_error() {
    let mut d = Design::new();
    d.declared.push(Variable::Scalar("top.x".into()));
    d.blocks.push(Block::Initial {
        label: vec![0],
        stmt: Statement::BlockingAssign {
            left: Expression::Var("top.x".into()),
            right: lit(Bit::One),
        },
    });
    d.atomics.push(AtomicSet {
        label: vec![9],
        positions: vec![1],
    });
    let err = Model::build(&d).err().expect("no block carries label 9");
    let msg = err.to_string();
    assert!(msg.contains("9"), "{msg}");
    assert!(msg.contains("names no block"), "{msg}");
}

#[test]
fn atomic_on_a_cont_assign_is_rejected() {
    let mut d = Design::new();
    d.declared.push(Variable::Scalar("top.x".into()));
    d.blocks.push(Block::ContAssign {
        label: vec![0],
        left: Expression::Var("top.x".into()),
        right: lit(Bit::One),
    });
    d.atomics.push(AtomicSet {
        label: vec![0],
        positions: vec![1],
    });
    let err = Model::build(&d)
        .err()
        .expect("assign blocks have no positions");
    let msg = err.to_string();
    assert!(msg.contains("continuous assignment"), "{msg}");
    assert!(msg.contains("bundled"), "{msg}");
}

#[test]
fn atomic_empty_position_list_is_rejected() {
    let mut d = Design::new();
    d.declared.push(Variable::Scalar("top.x".into()));
    d.blocks.push(Block::Initial {
        label: vec![0],
        stmt: Statement::BlockingAssign {
            left: Expression::Var("top.x".into()),
            right: lit(Bit::One),
        },
    });
    d.atomics.push(AtomicSet {
        label: vec![0],
        positions: vec![],
    });
    let err = Model::build(&d)
        .err()
        .expect("the grammar requires number+, but validate defensively");
    assert!(err.to_string().contains("empty"), "{}", err);
}

#[test]
fn atomic_duplicate_position_is_rejected() {
    let mut d = Design::new();
    d.declared.push(Variable::Scalar("top.x".into()));
    d.blocks.push(Block::Initial {
        label: vec![0],
        stmt: Statement::List(vec![
            Statement::BlockingAssign {
                left: Expression::Var("top.x".into()),
                right: lit(Bit::One),
            },
            Statement::BlockingAssign {
                left: Expression::Var("top.x".into()),
                right: lit(Bit::Zero),
            },
        ]),
    });
    d.atomics.push(AtomicSet {
        label: vec![0],
        positions: vec![1, 1, 2],
    });
    let err = Model::build(&d).err().expect("position 1 repeats");
    let msg = err.to_string();
    assert!(msg.contains("repeats position 1"), "{msg}");
}

#[test]
fn atomic_out_of_range_position_names_the_flattened_length() {
    // sv2vs maintains the position count independently; a mismatch must be
    // diagnosed precisely rather than silently truncated or panicking.
    let mut d = Design::new();
    d.declared.push(Variable::Scalar("top.x".into()));
    d.blocks.push(Block::Initial {
        label: vec![0],
        stmt: Statement::BlockingAssign {
            left: Expression::Var("top.x".into()),
            right: lit(Bit::One),
        },
    });
    d.atomics.push(AtomicSet {
        label: vec![0],
        positions: vec![1, 5],
    });
    let err = Model::build(&d).err().expect("only position 1 exists");
    let msg = err.to_string();
    assert!(msg.contains("position 5"), "{msg}");
    assert!(msg.contains("1 position"), "{msg}");
}

#[test]
fn atomic_position_zero_is_out_of_range() {
    let mut d = Design::new();
    d.declared.push(Variable::Scalar("top.x".into()));
    d.blocks.push(Block::Initial {
        label: vec![0],
        stmt: Statement::BlockingAssign {
            left: Expression::Var("top.x".into()),
            right: lit(Bit::One),
        },
    });
    d.atomics.push(AtomicSet {
        label: vec![0],
        positions: vec![0],
    });
    let err = Model::build(&d).err().expect("positions are 1-indexed");
    assert!(err.to_string().contains("position 0"), "{}", err);
}

#[test]
fn atomic_non_contiguous_positions_are_rejected() {
    let mut d = Design::new();
    d.declared.push(Variable::Scalar("top.x".into()));
    d.blocks.push(Block::Initial {
        label: vec![0],
        stmt: Statement::List(vec![
            Statement::BlockingAssign {
                left: Expression::Var("top.x".into()),
                right: lit(Bit::One),
            },
            Statement::BlockingAssign {
                left: Expression::Var("top.x".into()),
                right: lit(Bit::Zero),
            },
            Statement::BlockingAssign {
                left: Expression::Var("top.x".into()),
                right: lit(Bit::One),
            },
        ]),
    });
    d.atomics.push(AtomicSet {
        label: vec![0],
        positions: vec![1, 3],
    });
    let err = Model::build(&d).err().expect("1 and 3 skip 2");
    assert!(err.to_string().contains("not consecutive"), "{}", err);
}

#[test]
fn atomic_overlapping_sets_of_the_same_label_are_rejected() {
    let mut d = Design::new();
    d.declared.push(Variable::Scalar("top.x".into()));
    d.blocks.push(Block::Initial {
        label: vec![0],
        stmt: Statement::List(vec![
            Statement::BlockingAssign {
                left: Expression::Var("top.x".into()),
                right: lit(Bit::One),
            },
            Statement::BlockingAssign {
                left: Expression::Var("top.x".into()),
                right: lit(Bit::Zero),
            },
            Statement::BlockingAssign {
                left: Expression::Var("top.x".into()),
                right: lit(Bit::One),
            },
        ]),
    });
    d.atomics.push(AtomicSet {
        label: vec![0],
        positions: vec![1, 2],
    });
    d.atomics.push(AtomicSet {
        label: vec![0],
        positions: vec![2, 3],
    });
    let err = Model::build(&d).err().expect("position 2 is in both sets");
    assert!(err.to_string().contains("overlaps"), "{}", err);
}

#[test]
fn atomic_straight_line_always_comb_bound_is_the_full_length() {
    // Straight line (3 assigns + always_comb's synthesised `Wait`), so
    // `A` = every position gives a stage bound equal to the flattened length.
    let d = parse(
        "( block 0 ( always_comb ( ls ( := top.x top.c ) \
             ( := top.y top.c ) ( := top.z top.c ) ) ) )
             ( inputs top.c[0] ) ( declared top.x[0] top.y[0] top.z[0] )
             ( atomic 0 1 2 3 4 )",
    );
    let model = Model::build(&d).expect("valid atomic set");
    assert_eq!(model.procs[0].atomic.len(), 1);
    assert_eq!(model.procs[0].atomic[0].stages, 4);
    // S4: `Model::build` no longer gates this, it composes the run.
    assert!(Model::build(&d).is_ok());
}

#[test]
fn atomic_bound_is_the_longest_arm_not_the_sum() {
    // `if (c) x = 1; else begin y = 1; z = 1; end` under `always_comb`:
    // the else arm is longer, so the bound must be its path length, not
    // `then_len + else_len`.
    let d = parse(
        "( block 0 ( always_comb \
             ( if top.c ( := top.x 1'b1 ) \
             ( ls ( := top.y 1'b1 ) ( := top.z 1'b1 ) ) ) ) )
             ( inputs top.c[0] ) ( declared top.x[0] top.y[0] top.z[0] )
             ( atomic 0 1 2 3 4 5 )",
    );
    let model = Model::build(&d).expect("valid atomic set");
    // body: 1 branch, 2 then-assign, 3-4 else-assigns, 5 synthesised wait.
    assert_eq!(model.procs[0].body.len(), 5);
    // Longest path: 1 (branch) -> 3 -> 4 (else arm) -> 5 (wait) = 4 nodes.
    assert_eq!(model.procs[0].atomic[0].stages, 4);
}

#[test]
fn atomic_wait_in_the_middle_truncates_the_run() {
    // Firing `@(posedge clk)` parks the process, so position 3 (though in
    // `A`) is unreachable from 1 through the in-run graph: bound < `|A|`.
    let d = parse(
        "( block 0 ( initial ( ls ( := top.x 1'b1 ) \
             ( event ( ( posedge top.clk ) ) ( := top.y 1'b1 ) ) ) ) )
             ( inputs top.clk[0] ) ( declared top.x[0] top.y[0] )
             ( atomic 0 1 2 3 )",
    );
    let model = Model::build(&d).expect("valid atomic set");
    assert_eq!(model.procs[0].body.len(), 3);
    assert!(
        model.procs[0].atomic[0].stages < 3,
        "the wait at position 2 truncates the run: {}",
        model.procs[0].atomic[0].stages
    );
    assert_eq!(model.procs[0].atomic[0].stages, 2);
}

#[test]
fn atomic_zero_delay_loop_is_a_divergence_error() {
    // `always x = ~x;` with no timing control on any path: `A` covering
    // the whole (one-instruction) body makes step*_{l,A} loop forever
    // inside a single transition, a real non-termination, not an
    // invented rejection rule.
    let d = parse(
        "( block 0 ( always ( := top.x ( ~ top.x ) ) ) ) \
             ( declared top.x[0] ) ( atomic 0 1 )",
    );
    let err = Model::build(&d)
        .err()
        .expect("zero-delay loop must not terminate");
    let msg = err.to_string();
    assert!(msg.contains("does not terminate"), "{msg}");
    assert!(msg.contains('1'), "{msg}");
}

#[test]
fn atomic_clocked_always_does_not_diverge() {
    // The raw control-flow graph cycles back to position 1, but that edge
    // passes through the `Wait`, which contributes no in-run successor,
    // so the in-run graph is not cyclic and this must succeed.
    let d = parse(
        "( block 0 ( always ( event ( ( posedge top.clk ) ) \
             ( := top.x ( ~ top.x ) ) ) ) ) \
             ( inputs top.clk[0] ) ( declared top.x[0] ) ( atomic 0 1 2 )",
    );
    let model = Model::build(&d).expect("the wait breaks the cycle");
    assert_eq!(model.procs[0].body.len(), 2);
    assert_eq!(model.procs[0].atomic[0].stages, 2);
}

#[test]
fn atomic_over_a_native_loop_with_no_timing_control_is_refused() {
    // `--simulator-order` puts every position of a process into one
    // `( atomic ... )` set, so a native loop's back edge lands inside it. With
    // nothing in the body to park the process, `step*_{l,A}` would run the
    // loop forever inside a single transition, the same real divergence
    // `always x = ~x;` is, reached by a new route. It must be the existing
    // refusal, not a new rule and not a hang.
    let d = parse(
        "( block 0 ( always ( while top.c ( := top.x ( ~ top.x ) ) ) ) ) \
             ( inputs top.c[0] ) ( declared top.x[0] ) ( atomic 0 1 2 3 )",
    );
    let err = Model::build(&d)
        .err()
        .expect("a loop with no timing control cannot be atomic");
    let msg = err.to_string();
    assert!(msg.contains("does not terminate"), "{msg}");
}

#[test]
fn atomic_over_a_forever_that_parks_is_accepted() {
    // The clock generator every `forever` in the corpus actually is:
    // `forever #10 clk = ~clk;`. The back edge passes through the `Delay`,
    // which contributes no in-run successor, so the in-run graph is
    // acyclic even though the position graph is not, and
    // `--simulator-order` keeps working on it.
    let d = parse(
        "( block 0 ( initial ( forever ( delay 10 ( := top.clk ( ~ top.clk ) ) ) ) ) ) \
             ( inputs ) ( declared top.clk[0] ) ( atomic 0 1 2 )",
    );
    let model = Model::build(&d).expect("the delay breaks the in-run cycle");
    assert_eq!(model.procs[0].body.len(), 2);
}

#[test]
fn a_native_loop_without_an_atomic_set_encodes() {
    // No `( atomic ... )`, so nothing composes the run into one transition and
    // the back edge is just an ordinary pc successor, the per-position
    // transition relation handles it the way it handles any state machine.
    let smv = encode(&parse(
        "( block 0 ( always ( ls ( event ( ( posedge top.clk ) ) ( noop ) ) \
             ( while top.c ( := top.x ( ~ top.x ) ) ) ) ) ) \
             ( inputs top.clk[0] top.c[0] ) ( declared top.x[0] )",
    ))
    .expect("a loop needs no atomic set to encode");
    // wait(1), its noop(2), guard(3), body(4), loop exit(5)
    assert!(
        smv.contains("p0$pc : 1..5;"),
        "expected 5 positions in:\n{smv}"
    );
    let pc = define_line(&smv, "next(p0$pc)");
    assert!(
        pc.contains("p0$pc = 4 : 3;"),
        "the body must step *back* to the guard, got:\n{pc}"
    );
    assert!(
        pc.contains("p0$pc = 3 : (case ((top$c$val & top$c$kwn) != 0ub1_0) : 4; TRUE : 5;"),
        "the guard must branch to body or exit, got:\n{pc}"
    );
}

#[test]
fn atomic_constant_true_branch_does_not_diverge() {
    let d = parse(&constant_branch_ir("1'b1"));
    let model = Model::build(&d).expect("the else arm can never be taken");
    assert_eq!(model.procs[0].body.len(), 5);
    // 3 -> 4 -> 1 -> 2, ending at the delay that parks the process.
    assert_eq!(model.procs[0].atomic[0].stages, 4);
    assert!(Model::build(&d).is_ok());
}

#[test]
fn atomic_closed_term_branch_condition_is_evaluated() {
    // `always3.1.5D`/`5E`/`5F`: the condition is an operator applied to
    // literals, not a literal, a fold that only matched literals would
    // still refuse these three.
    for cond in ["( && 1'b1 1'b1 )", "( & 1'b1 1'b1 )", "( | 1'b1 1'b0 )"] {
        let d = parse(&constant_branch_ir(cond));
        let model = Model::build(&d).unwrap_or_else(|e| panic!("{cond}: {e}"));
        assert_eq!(model.procs[0].atomic[0].stages, 4, "{cond}");
    }
}

#[test]
fn atomic_variable_branch_condition_still_diverges() {
    // The refusal is right here: `always if (c) begin #1; ... end` with a
    // free `c` is a zero-delay loop whenever `c` is false, and a real
    // simulator hangs on it too.
    let err = Model::build(&parse(&constant_branch_ir("top.c")))
        .err()
        .expect("a data-dependent condition keeps both arms");
    let msg = err.to_string();
    assert!(msg.contains("does not terminate"), "{msg}");
    assert!(msg.contains("[1, 5]"), "{msg}");
}

#[test]
fn atomic_x_branch_condition_folds_nothing() {
    // The condition's truth value is x, neither known-true nor
    // known-false, so both arms stay, and the diagnostic is unchanged.
    for cond in ["1'bx", "( && 1'bx 1'b1 )"] {
        let err = Model::build(&parse(&constant_branch_ir(cond)))
            .err()
            .unwrap_or_else(|| panic!("{cond} must fold nothing"));
        let msg = err.to_string();
        assert!(msg.contains("does not terminate"), "{cond}: {msg}");
        assert!(msg.contains("[1, 5]"), "{cond}: {msg}");
    }
}

#[test]
fn atomic_constant_false_branch_still_diverges() {
    // The fold is not a licence to accept: folding `( ! 1'b1 )` to the
    // else arm leaves exactly the zero-delay cycle 1 -> 5 -> 1, and the
    // body's only delay is now unreachable.
    let err = Model::build(&parse(&constant_branch_ir("( ! 1'b1 )")))
        .err()
        .expect("the taken arm is the one with no timing control");
    let msg = err.to_string();
    assert!(msg.contains("does not terminate"), "{msg}");
    assert!(msg.contains("[1, 5]"), "{msg}");
}

#[test]
fn atomic_constant_branch_shrinks_the_stage_bound() {
    // The twin of `atomic_bound_is_the_longest_arm_not_the_sum`, whose
    // variable condition costs 4 stages for the same body: unblocking a
    // refusal is not enough, a bound inflated by an arm that is never
    // taken is silent wasted state in every transition.
    let ir = |cond: &str| {
        format!(
            "( block 0 ( always_comb \
                 ( if {cond} ( := top.x 1'b1 ) \
                 ( ls ( := top.y 1'b1 ) ( := top.z 1'b1 ) ) ) ) )
                 ( inputs top.c[0] ) ( declared top.x[0] top.y[0] top.z[0] )
                 ( atomic 0 1 2 3 4 5 )"
        )
    };
    let stages = |cond: &str| {
        Model::build(&parse(&ir(cond)))
            .expect("valid atomic set")
            .procs[0]
            .atomic[0]
            .stages
    };
    // 1 (branch) -> 2 (then) -> 5 (wait): the short arm, not the long one.
    assert_eq!(stages("1'b1"), 3);
    assert_eq!(stages("top.c"), 4, "a variable condition keeps both arms");
    assert_eq!(stages("1'bx"), 4, "an x truth value folds nothing");
}

#[test]
fn const_fold_agrees_with_emit_trans_on_closed_conditions() {
    // The hazard the fold carries: a fold that disagrees with
    // `emit_trans`'s `is_true()` computes the bound for a graph the model
    // does not follow. So hand nuXmv the very expression `emit_trans`
    // emits and require the fold to have picked the same arm.
    //
    // `expect` is the fold's own verdict, asserted separately so the
    // agreement check cannot pass by folding nothing at all.
    let cases: [(&str, Option<bool>); 14] = [
        ("1'b1", Some(true)),
        ("1'b0", Some(false)),
        ("1'bx", None),
        ("1'bz", None),
        // A vector is true on any known-1 bit, x only without one.
        ("2'b10", Some(true)),
        ("2'b1x", Some(true)),
        ("2'b0x", None),
        ("4'b0000", Some(false)),
        ("( && 1'b1 1'b1 )", Some(true)),
        ("( && 1'b0 1'bx )", Some(false)),
        ("( || 1'bx 1'b1 )", Some(true)),
        ("( u& 4'b1111 )", Some(true)),
        ("( ^ 3'b011 3'b010 )", Some(true)),
        // Widening: `4'sb1000` sign-extends to `8'b11111000`, so the
        // `&` is non-zero. Zero-extending it would fold to false.
        ("( & 8'b11110000 4'sb1000 )", Some(true)),
    ];
    if !crate::nuxmv::nuxmv_available() {
        eprintln!("skipping: nuXmv not on PATH");
        return;
    }
    for (src, expect) in cases {
        let d = parse(&format!(
            "( block 0 ( initial ( if {src} ( noop ) ) ) ) ( declared top.x[0] )"
        ));
        let Block::Initial {
            stmt: Statement::IfThenElse { cond, .. },
            ..
        } = &d.blocks[0]
        else {
            panic!("{src}: expected a lone if");
        };
        assert_eq!(const_branch_arm(cond), expect, "{src}");
        let Some(folded) = expect else { continue };
        // `INVARSPEC` over a closed expression: nuXmv either finds no
        // counterexample (it is true) or falsifies it at once.
        let c = ExprCtx::new(&d);
        let rail = emit_expr(cond, &c).expect("closed term lowers");
        let probe = format!(
            "MODULE main\nVAR dummy : boolean;\nASSIGN next(dummy) := dummy;\n\
                 {}INVARSPEC {};\n",
            c.shared_defines(),
            rail.is_true()
        );
        let holds = matches!(
            crate::nuxmv::run_bmc(&probe, 1).expect("nuXmv"),
            crate::nuxmv::Verdict::Holds { .. }
        );
        assert_eq!(
            folded, holds,
            "{src}: the fold and `emit_trans`'s own arm choice disagree"
        );
    }
}

#[test]
fn both_b7_trailers_encode() {
    // Neither trailer is a gate any more: `( atomic ... )` is the
    // composed transition and `( bundled ... )` is one shared `sched`
    // value.
    let d = parse(
        "( block 0 ( always_comb ( := top.x top.c ) ) ) \
             ( inputs top.c[0] ) ( declared top.x[0] ) ( atomic 0 1 2 )",
    );
    assert!(Model::build(&d).is_ok());

    let b = parse(
        "( block 0 ( assign top.x top.c ) ) \
             ( inputs top.c[0] ) ( declared top.x[0] ) ( bundled 0 )",
    );
    assert!(Model::build(&b).is_ok());
}

#[test]
fn atomic_entry_state_is_not_restated_at_all() {
    // The first consequence of a positional chain: the state a run starts
    // from has no copy. A read of a name nothing has written resolves to the
    // base rail, so there is no `p0$a0$...` rail, and the first write reads
    // `top$c$val` straight out of `σ`.
    //
    // `( <= top.q ... )` is here so the run has a queued half as well as an
    // immediate one.
    let d = parse(
        "( block 0 ( always_comb ( ls ( := top.x top.c ) ( <= top.q top.c ) ) ) ) \
             ( inputs top.c[0] ) ( declared top.x[0] top.q[0] ) ( atomic 0 1 2 3 )",
    );
    let smv = encode(&d).expect("encodable");
    for stale in [
        "p0$a0$top$x$val",
        "p0$a0$top$q$nba_pending",
        "p0$a0$pc",
        "p0$a0$flag",
        "p0$a0$deadline",
    ] {
        assert!(!has_define(&smv, stale), "`{stale}` is a restated rail");
    }
    assert!(define_line(&smv, "p0$q1$top$x$val").contains("top$c$val"));
    assert!(define_line(&smv, "p0$q2$top$q$nba_pending").contains("TRUE"));
    // The run's own accumulators are its contribution to `a` and `seen`,
    // never a copy of them.
    assert!(define_line(&smv, "p0$a$fail").contains("FALSE"));
    assert!(define_line(&smv, "p0$a$seen").contains("FALSE"));
    // `live_0` is "the run fires here", not a constant, and it ranges
    // over the firing positions. `always_comb`'s synthesised wait
    // at position 2 parks the process at its resume position, which is 1,
    // so `p$pc` is never 2 between transitions and an arm for it would
    // claim a firing that cannot happen.
    let live = define_line(&smv, "p0$a0$live");
    assert!(live.contains("p0$pc = 1"), "{live}");
    assert!(
        !live.contains("p0$pc = 2"),
        "position 2 is only ever passed through inside a run:\n{live}"
    );
}

#[test]
fn atomic_adds_no_ghost_state() {
    // The whole point of the design: `p{i}$a{j}$...` are DEFINEs over `σ`,
    // never VARs. `σ = (x⃗, y⃗, s⃗, t, a)` is unchanged by an atomic set.
    let d = parse(
        "( block 0 ( always_comb ( ls ( := top.x top.c ) ( := top.y top.x ) ) ) ) \
             ( inputs top.c[0] ) ( declared top.x[0] top.y[0] ) ( atomic 0 1 2 3 )",
    );
    let smv = encode(&d).expect("encodable");
    let vars = smv
        .split("DEFINE")
        .next()
        .expect("a VAR section precedes the first DEFINE");
    assert!(
        !vars.contains("$q1$") && !vars.contains("$a$"),
        "a chain name leaked into VAR, it must be a DEFINE:\n{vars}"
    );
    assert!(!smv.contains("$locked"), "the rejected lock design is back");
}

#[test]
fn atomic_chains_a_blocking_write_into_the_position_that_reads_it() {
    // `x = c; y = x;` in one run. Position 1 writes `x` from the state's
    // `c`; position 2 must read position 1's `x`, not `top$x$val`,
    // that chaining is what makes the run a composition rather than a set
    // of independent micro-steps.
    let d = parse(
        "( block 0 ( always_comb ( ls ( := top.x top.c ) ( := top.y top.x ) ) ) ) \
             ( inputs top.c[0] ) ( declared top.x[0] top.y[0] ) ( atomic 0 1 2 3 )",
    );
    let smv = encode(&d).expect("encodable");
    let y = define_line(&smv, "p0$q2$top$y$val");
    assert!(
        y.contains("p0$q1$top$x$val"),
        "position 2 must read position 1's `x`:\n{y}"
    );
    // Position 1's `x` reads the free input straight out of `σ`, one
    // sample for the whole run, which is the free-input wart's remedy. `top.c`
    // an input the run cannot write, so it has no definition to resolve
    // to. The single-sample property does not come from a rail anyway:
    // the whole chain is DEFINEs over one `σ`, so every position that
    // names `top$c$val` names the same value.
    let x = define_line(&smv, "p0$q1$top$x$val");
    assert!(
        x.contains("top$c$val") && !x.contains("$top$c$val)"),
        "position 1 reads the state's `c`, which nothing restates:\n{x}"
    );
}

#[test]
fn atomic_replaces_the_per_position_write_arms() {
    // The positions in `A` no longer contribute `sched = p0 & p0$pc = k`
    // arms; one arm guarded by `live_0` delivers the run's merged result
    // instead.
    let d = parse(
        "( block 0 ( always_comb ( ls ( := top.x top.c ) ( := top.y top.x ) ) ) ) \
             ( inputs top.c[0] ) ( declared top.x[0] top.y[0] ) ( atomic 0 1 2 3 )",
    );
    let smv = encode(&d).expect("encodable");
    let new_y = define_line(&smv, "top$y$new_val");
    assert!(
        new_y.contains("p0$a0$live"),
        "the atomic arm is missing:\n{new_y}"
    );
    assert!(
        !new_y.contains("p0$pc = 2"),
        "a micro-step arm survived for a position inside the run:\n{new_y}"
    );
}

#[test]
fn atomic_leaves_positions_outside_the_set_alone() {
    // A run over positions 1..2 of a 3-position body: position 3 keeps
    // today's micro-step arm. The paper extends `Atomic_l` to a partition
    // by singletons, so a position outside every set is rule Always'
    // with `|A| = 1`, i.e. exactly the existing path.
    let d = parse(
        "( block 0 ( initial ( ls ( := top.x 1'b1 ) ( := top.y 1'b1 ) \
             ( := top.z 1'b1 ) ) ) ) \
             ( declared top.x[0] top.y[0] top.z[0] ) ( atomic 0 1 2 )",
    );
    let smv = encode(&d).expect("encodable");
    let new_z = define_line(&smv, "top$z$new_val");
    assert!(
        new_z.contains("p0$pc = 3"),
        "position 3 is outside the run and must keep its arm:\n{new_z}"
    );
    assert!(
        !new_z.contains("p0$a0$live"),
        "`z` is not written inside the run:\n{new_z}"
    );
}

#[test]
fn atomic_nba_pending_is_path_sensitive() {
    // A micro-step `<=` sets `nba_pending := TRUE` unconditionally, but a
    // run that branched away from the `<=` never queued anything. So the
    // atomic arm must deliver the staged `nba_pending`, not `TRUE`.
    let d = parse(
        "( block 0 ( always ( event ( ( posedge top.clk ) ) \
             ( if top.c ( <= top.q 1'b1 ) ( noop ) ) ) ) ) \
             ( inputs top.clk[0] top.c[0] ) ( declared top.q[0] ) \
             ( atomic 0 1 2 3 4 )",
    );
    let smv = encode(&d).expect("encodable");
    let pend = define_line(&smv, "top$q$nba_new_pending");
    assert!(
        pend.contains("$nba_pending"),
        "the atomic arm must carry the staged pending flag:\n{pend}"
    );
    let atomic_arm = pend
        .split("p0$a0$live")
        .nth(1)
        .expect("an atomic arm in the pending case");
    assert!(
        atomic_arm.contains("p0$a$top$q$nba_pending"),
        "the atomic arm's value must be the run's result, not TRUE:\n{pend}"
    );
}

#[test]
fn atomic_branch_makes_liveness_data_dependent() {
    // `if (c) x = 1; else y = 1;` with both arms inside `A`: whether the
    // run continues past the branch is not data-dependent here (both
    // successors are in `A`), but the arms are, so the branch's pc update
    // must survive into the staged chain.
    let d = parse(
        "( block 0 ( always_comb ( if top.c ( := top.x 1'b1 ) \
             ( := top.y 1'b1 ) ) ) ) \
             ( inputs top.c[0] ) ( declared top.x[0] top.y[0] ) \
             ( atomic 0 1 2 3 4 )",
    );
    let smv = encode(&d).expect("encodable");
    // Both arms are reachable, and each is live exactly on its own side
    // of the condition, that is where the branch survives into the
    // chain, since `pc` no longer threads through it.
    let then_live = define_line(&smv, "p0$q2$live");
    let else_live = define_line(&smv, "p0$q3$live");
    assert!(then_live.contains("top$c$val"), "{then_live}");
    assert!(
        else_live.contains("!"),
        "the else arm is negated: {else_live}"
    );
    // Position 2 writes `x`, position 3 writes `y`, and neither restates
    // the other's name.
    assert!(has_define(&smv, "p0$q2$top$x$val"));
    assert!(has_define(&smv, "p0$q3$top$y$val"));
    assert!(!has_define(&smv, "p0$q2$top$y$val"));
    assert!(!has_define(&smv, "p0$q3$top$x$val"));
}

#[test]
fn atomic_a_wait_ends_the_run() {
    // `x = 1; @(posedge clk) y = 1;` with `A` = the whole body. Firing at
    // position 1 runs the assignment and then executes the wait at
    // position 2, which parks the process, `step*`'s "otherwise" case,
    // so the wait has no in-run successor and the run's result is read
    // off it.
    //
    // Position 3 is not dead code: the process wakes with `p$pc = 3`, so
    // a later transition enters the run at 3. That is why it still
    // belongs to the composed path and not to the micro-step one.
    let d = parse(
        "( block 0 ( initial ( ls ( := top.x 1'b1 ) \
             ( event ( ( posedge top.clk ) ) ( := top.y 1'b1 ) ) ) ) ) \
             ( inputs top.clk[0] ) ( declared top.x[0] top.y[0] ) \
             ( atomic 0 1 2 3 )",
    );
    let smv = encode(&d).expect("encodable");
    // A run reaches position 2 only by stepping there from 1, so it is
    // not a firing position: the firing positions are 1 and the
    // wait's resume position 3.
    let live0 = define_line(&smv, "p0$a0$live");
    assert!(
        !live0.contains("p0$pc = 2"),
        "the wait is passed through, never fired at:\n{live0}"
    );
    // The wait has no in-run successor, so the run stops there and the
    // result of a run that fired at 1 is read off position 2.
    let pc = define_line(&smv, "p0$a$pc");
    assert!(
        pc.contains(": 3"),
        "the wait parks at its resume position:\n{pc}"
    );
    let flag = define_line(&smv, "p0$a$flag");
    assert!(flag.contains("wait_event"), "{flag}");
    // Position 2 writes nothing, so it defines nothing: a read past it
    // resolves to position 1's `x`, and `y`, written only at 3, which no
    // run reaches from 1, has no definition on that path at all.
    assert!(!has_define(&smv, "p0$q2$top$x$val"));
    assert!(!has_define(&smv, "p0$q2$top$y$val"));
    assert!(has_define(&smv, "p0$q1$top$x$val"));
    assert!(has_define(&smv, "p0$q3$top$y$val"));
    // Every position is in the set, so none keeps a micro-step arm.
    let new_y = define_line(&smv, "top$y$new_val");
    assert!(
        !new_y.contains("p0$pc = 3") && new_y.contains("p0$a0$live"),
        "the whole body is atomic; nothing should micro-step:\n{new_y}"
    );
}

#[test]
fn atomic_run_accumulates_assertions_and_time_does_not_advance() {
    let d = parse(
        "( block 0 ( always_comb ( ls ( := top.y ( ~ top.d ) ) \
             ( assert ( === top.y ( ~ top.d ) ) ) ) ) ) \
             ( inputs top.d[0] ) ( declared top.y[0] ) ( atomic 0 1 2 3 )",
    );
    let smv = encode(&d).expect("encodable");
    // Every position that can reach the assert contributes a disjunct;
    // the accumulator is the run's own, never a copy of `a`.
    let fail = define_line(&smv, "p0$a$fail");
    assert!(
        fail.contains("live") && fail.contains('!'),
        "the assert's failure is a disjunct of the run's:\n{fail}"
    );
    assert!(
        !fail.contains(" a "),
        "`a` is raised outside the run:\n{fail}"
    );
    let a = smv
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("next(a) := "))
        .expect("next(a)");
    assert!(a.contains("p0$a"), "the run must contribute to `a`:\n{a}");
    // `t` advances only under `sched = time`, so a run cannot move it.
    let t = define_line(&smv, "t$new");
    assert!(t.contains("sched = time"), "{t}");
    assert!(!t.contains("p0$a"), "a run must not advance time:\n{t}");
}

#[test]
fn atomic_delay_parks_the_run_and_keeps_the_transition_s_own_t() {
    // `x = 1; #3 y = 1; assert(y);` with `A` = the whole body. A `Delay`
    // ends the run exactly as a `Wait` does, and its deadline is `t + d`
    // against the `t` the transition started from, `t` never advances
    // inside a run, only `sched = time` moves it.
    let d = parse(
        "( block 0 ( initial ( ls ( := top.x 1'b1 ) \
             ( delay 3 ( := top.y 1'b1 ) ) ( assert top.y ) ) ) ) \
             ( declared top.x[0] top.y[0] ) ( atomic 0 1 2 3 4 )",
    );
    let smv = encode(&d).expect("encodable");
    // Position 2 is reached only by stepping from 1, so it is not a
    // firing position; the firing positions are 1, the delay's
    // resume position 3, and the terminating assert at 4.
    let live0 = define_line(&smv, "p0$a0$live");
    assert!(!live0.contains("p0$pc = 2"), "{live0}");
    // The delay has no in-run successor, so it is where a run that fired
    // at 1 stops, and the deadline it leaves is `t + 3` against the `t`
    // the transition started from.
    let dl = define_line(&smv, "p0$a$deadline");
    assert!(
        dl.contains(": t + 0ud6_3"),
        "the deadline is relative to the transition's `t`:\n{dl}"
    );
    assert!(
        dl.contains("p0$q2$live") || dl.contains("p0$q1$live"),
        "guarded by reaching the delay:\n{dl}"
    );
}

#[test]
fn atomic_merges_disjoint_sets_of_one_process_into_one_chain() {
    // Two disjoint sets on one label share a single positional namespace
    // (`RailView::Staged` carries no run index). Sound because the paper's
    // sets are pairwise disjoint and `step*_{l,A}` stops the moment a
    // successor leaves `A`, so a run can never cross into the other set.
    let d = parse(
        "( block 0 ( initial ( ls ( := top.x 1'b1 ) ( := top.y 1'b1 ) \
             ( := top.z 1'b1 ) ( := top.w 1'b1 ) ) ) ) \
             ( declared top.x[0] top.y[0] top.z[0] top.w[0] ) \
             ( atomic 0 1 2 ) ( atomic 0 3 4 )",
    );
    let smv = encode(&d).expect("encodable");
    let live = define_line(&smv, "p0$a0$live");
    // 1 starts the first run; 3 starts the second, entered because the
    // step from 2 leaves the first set and so ends its run; 4 is where
    // the body terminates and `pc` stays put. 2 is reached only by
    // continuing the first run, so it is not a firing position.
    for k in [1, 3, 4] {
        assert!(live.contains(&format!("p0$pc = {k}")), "{live}");
    }
    assert!(
        !live.contains("p0$pc = 2"),
        "position 2 is only ever passed through inside a run:\n{live}"
    );
    // One namespace over both sets: every position writes into it once,
    // and both runs' results merge into the one `p0$a$...`.
    for (k, name) in [(1, "x"), (2, "y"), (3, "z"), (4, "w")] {
        assert!(
            has_define(&smv, &format!("p0$q{k}$top${name}$val")),
            "position {k} must define `top.{name}` in the one chain"
        );
        assert!(has_define(&smv, &format!("p0$a$top${name}$val")));
    }
    // Position 2's successor 3 leaves the first set, so the run ends
    // there, which is why 3 is a firing position and 2 is not, and why
    // the merged result reads `y` off position 2 rather than off 4.
    let x = define_line(&smv, "p0$a$top$x$val");
    assert!(
        x.contains("p0$q1$top$x$val") && !x.contains("p0$q4"),
        "the first run stops at 2:\n{x}"
    );
}

#[test]
fn atomic_chain_is_linear_on_a_straight_line_body() {
    // Every position of a run used to get an arm at every stage, so the chain
    // was O(|A|^2) and one 8169-position corpus file extrapolated to ~26 GB of
    // SMV. A run is not interruptible, so the only position it can start at
    // is the one the process is parked on, which on a straight line makes
    // stage `j` about one position.
    //
    // Straight-line is the case this test pins, and it is the only case that
    // is linear: a branch whose arms differ in length reconverges at two
    // different stages, so one position lands on several levels and the
    // spread grows again. Measured on `xnor_test.v`, whose loop body branches,
    // the narrowing is ~17x and still quadratic, which is why
    // `$BMC_MAX_ATOMIC` exists as well.
    //
    // Doubling the body must therefore roughly double the arms, not
    // quadruple them. Counted as `pc = k` guards, which is one per position
    // per stage it can be reached at.
    let arms = |n: usize| {
        let smv = encode(&parse(&straight_line_atomic(n))).expect("encodable");
        smv.matches("$pc = ").count()
    };
    let (small, big) = (arms(10), arms(20));
    assert!(
        big < small * 3,
        "doubling a straight-line body must not square the chain: \
             {small} arms at 10 positions, {big} at 20"
    );
}

#[test]
fn atomic_chain_names_each_position_once() {
    // The sharper statement behind the growth test: the chain is a graph over
    // positions, so a 12-assignment body plus `always_comb`'s synthesised wait
    // is 13 nodes and 12 edges however many step counts reach them, and it can
    // stop in exactly one place.
    let smv = encode(&parse(&straight_line_atomic(12))).expect("encodable");
    let header = smv
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("-- process 0: composed atomic run"))
        .expect("the chain header names its size");
    assert!(
        header.contains("13 position(s), 12 in-run edge(s), 1 exit(s)"),
        "one node per position on a straight line:\n{header}"
    );
    // And `live` is one predicate for the whole run: every edge is taken
    // unconditionally, so no position needs a define of its own past the
    // firing position's.
    assert_eq!(
        smv.matches("$live := ").count(),
        2,
        "a straight-line run is live in one place (plus `live_0`):\n{smv}"
    );
}

#[test]
fn atomic_chain_past_the_budget_is_refused_with_a_reason() {
    // The conservative half. The narrowing above makes ordinary designs
    // cheap, but a body of thousands of unrolled positions still encodes to a
    // model no solver could be handed, and a detected refusal beats an encode
    // that dies at 26 GB.
    //
    // Stated against `DEFAULT_MAX_ATOMIC` rather than by setting
    // `$BMC_MAX_ATOMIC`: the budget is read from the process environment,
    // and `cargo test` runs these threads concurrently, so a test that
    // moved the knob would change what its neighbours encode.
    let big = parse(&parked_atomic(1200));
    let msg = Model::build(&big)
        .err()
        .expect("1200 stopping places over 1200 names is past the default")
        .to_string();
    assert!(msg.contains("too large to encode"), "{msg}");
    assert!(
        msg.contains("BMC_MAX_ATOMIC"),
        "the reason names the knob: {msg}"
    );
    assert!(
        msg.contains("--simulator-order"),
        "the reason names the way out: {msg}"
    );

    // And it is a ceiling, not a refusal of unrolled bodies as such:
    // the same shape well under it still encodes.
    let ok = parse(&parked_atomic(800));
    assert!(
        Model::build(&ok).is_ok(),
        "the default must not refuse an ordinary body"
    );
    // The straight-line body of the same length is not near it: the chain
    // the `stages × rails` term out, so length alone no longer costs.
    assert!(
        Model::build(&parse(&straight_line_atomic(1200))).is_ok(),
        "a straight-line run is linear in its length"
    );
}

#[test]
fn a_body_deeper_than_the_stack_is_walked_iteratively() {
    // `sv2vs` unrolls loops, so the in-run DAG's depth is the design's to
    // choose: the corpus has a 458763-position block. A recursive walk
    // overflowed the stack there and aborted the process, which is strictly
    // worse than any refusal, since a crash cannot be labelled.
    //
    // 20k is far past the ~10k frames the old walk died at. It is also
    // encoded rather than refused, which walks the graph three more times,
    // reverse postorder, dominators, and the SSA renaming, each of them as
    // deep as the body.
    let d = parse(&straight_line_atomic(20_000));
    let smv = encode(&d).expect("linear in its length, and iteratively walked");
    assert!(
        smv.contains("20001 position(s)"),
        "the whole body is one chain"
    );
}

#[test]
fn a_chain_the_analysis_could_not_finish_is_refused_at_any_budget() {
    // The one hard limit. The cost model is exact and cheap in every term but
    // the φs, and the φ sites come from a dominance frontier that can be
    // quadratic in the body, `array4.v`'s is ~10^10 pairs. So the cheap terms
    // are priced first, and a chain past the budget on those alone never
    // reaches the walk.
    //
    // What makes this a refusal rather than a smaller encoding: the chain in
    // hand is missing φs, and a missing φ is a read resolving to a definition
    // the taken path did not make. That is a wrong verdict, so it must not be
    // reachable by turning the ceiling off.
    let big = parse(&parked_atomic(1200));
    let msg = Model::build_within(&big, EncodeOptions::default(), usize::MAX)
        .map(|m| m.emit_relation().err())
        .expect("with no ceiling the model builds")
        .expect("but the chain the analysis stopped on cannot be emitted")
        .to_string();
    assert!(msg.contains("too large to encode"), "{msg}");
    assert!(
        msg.contains("does not switch it off"),
        "the reason has to say the knob will not help: {msg}"
    );
}

#[test]
fn atomic_chain_cost_counts_stages_written_rails_and_sites() {
    // The budget is only as meaningful as what it counts: the rails a
    // stage actually emits (two per blocking target, three per queued
    // one) plus the chain's own seven scalars, and the arms each
    // reachable site contributes.
    let chain = AtomicChain {
        pos: vec![1, 2, 3],
        edges: 2,
        def_rails: 4,
        phi_rails: 6,
        exits: 1,
        ..AtomicChain::default()
    };
    assert_eq!(atomic_chain_cost(&chain, 4), 3 + 2 + 4 + 6 + (4 + 7));
    // Monotone in every term, and in the exit count scaled by the rails
    //, the merged result is the one place the whole written width is
    // still paid for once per place the run can stop.
    let more_exits = AtomicChain {
        exits: 3,
        ..AtomicChain {
            pos: vec![1, 2, 3],
            edges: 2,
            def_rails: 4,
            phi_rails: 6,
            exits: 1,
            ..AtomicChain::default()
        }
    };
    assert!(atomic_chain_cost(&more_exits, 4) > atomic_chain_cost(&chain, 4));
}

#[test]
fn atomic_chain_omits_rails_the_run_cannot_write() {
    // `top.w` is declared but never assigned, and `top.y` is a free
    // input. Neither can change inside the run, so neither costs a rail
    // at any stage, the identity-rail term is what refuses `array4.v`.
    let d = parse(
        "( block 0 ( always_comb ( ls ( := top.x top.y ) ( := top.z top.x ) ) ) ) \
             ( inputs top.y[0] ) ( declared top.x[0] top.z[0] top.w[0] ) \
             ( atomic 0 1 2 )",
    );
    let smv = encode(&d).expect("encodable");
    for slot in ["q1", "q2", "q3", "m1", "m2", "m3", "a"] {
        for unwritten in ["top$w", "top$y"] {
            for suffix in ["val", "kwn", "nba_val", "nba_kwn", "nba_pending"] {
                let n = format!("p0${slot}${unwritten}${suffix}");
                assert!(!has_define(&smv, &n), "`{n}` is a rail no run can write");
            }
        }
    }
    // What the run writes is named exactly where it writes it, and once
    // more in the merged result, never at a position that leaves it
    // alone.
    assert!(has_define(&smv, "p0$q1$top$x$val"));
    assert!(has_define(&smv, "p0$q2$top$z$val"));
    assert!(has_define(&smv, "p0$a$top$x$val"));
    assert!(has_define(&smv, "p0$a$top$z$val"));
    assert!(
        !has_define(&smv, "p0$q2$top$x$val") && !has_define(&smv, "p0$q1$top$z$val"),
        "a position that does not write a name must not restate it"
    );
}

#[test]
fn a_read_of_an_unwritten_variable_names_the_base_rail() {
    // The other half of the omission: nothing in the run writes `top.y`,
    // so the read of it has no definition to resolve to and has to name
    // `top$y$val` itself.
    let d = parse(
        "( block 0 ( always_comb ( ls ( := top.x top.y ) ( := top.z top.x ) ) ) ) \
             ( inputs top.y[0] ) ( declared top.x[0] top.z[0] top.w[0] ) \
             ( atomic 0 1 2 )",
    );
    let smv = encode(&d).expect("encodable");
    let x1 = define_line(&smv, "p0$q1$top$x$val");
    assert!(x1.contains("top$y$val"), "{x1}");
    assert!(!x1.contains("$top$y$val)"), "{x1}");
}

#[test]
fn a_read_of_a_written_variable_names_the_position_that_wrote_it() {
    // The falsification side, and the reason this is not a five-line
    // change: `top.x` is written by the run, so the read at position 2
    // must name position 1's definition. Resolving it to the base rail
    // leaves a model that still checks and still terminates, with the
    // value from before the run, and so the wrong verdict.
    let d = parse(
        "( block 0 ( always_comb ( ls ( := top.x top.y ) ( := top.z top.x ) ) ) ) \
             ( inputs top.y[0] ) ( declared top.x[0] top.z[0] top.w[0] ) \
             ( atomic 0 1 2 )",
    );
    let smv = encode(&d).expect("encodable");
    let z2 = define_line(&smv, "p0$q2$top$z$val");
    assert!(
        z2.contains("p0$q1$top$x$val"),
        "the second statement reads what the first wrote:\n{z2}"
    );
}

#[test]
fn a_join_reads_a_merge_of_both_arms_that_wrote_it() {
    // The dangerous half, stated on the shape a stage-indexed chain has no
    // analogue for. `if (c) x = 1; else x = 0; y = x;`: the read of `x` at
    // the join is reached by two definitions, so it must resolve to a merge
    // of them, not to either one.
    //
    // Resolving it to one arm is not a crash and not a malformed model: it is
    // a model that checks, terminates, and answers about a design whose
    // `else` branch never happened. Only a falsification-side test sees it,
    // which is why this asserts both operands are present.
    let d = parse(
        "( block 0 ( always_comb ( ls ( if top.c ( := top.x 1'b1 ) \
             ( := top.x 1'b0 ) ) ( := top.y top.x ) ) ) ) \
             ( inputs top.c[0] ) ( declared top.x[0] top.y[0] ) \
             ( atomic 0 1 2 3 4 5 )",
    );
    let smv = encode(&d).expect("encodable");
    // 1 = the branch, 2 = then, 3 = else, 4 = `y = x`, 5 = the wait.
    let merged = define_line(&smv, "p0$m4$top$x$val");
    assert!(
        merged.contains("p0$q2$top$x$val") && merged.contains("p0$q3$top$x$val"),
        "the merge must carry both arms:\n{merged}"
    );
    // Each operand is guarded by the arm that produced it, so exactly one
    // of them is selected on any run.
    assert!(
        merged.contains("p0$q2$live") && merged.contains("p0$q3$live"),
        "each operand is guarded by its own arm's liveness:\n{merged}"
    );
    let y = define_line(&smv, "p0$q4$top$y$val");
    assert!(
        y.contains("p0$m4$top$x$val"),
        "the join reads the merge, not an arm:\n{y}"
    );
    assert!(
        !y.contains("p0$q2$top$x$val") && !y.contains("p0$q3$top$x$val"),
        "reading one arm directly is the silent-wrong-verdict bug:\n{y}"
    );
}

#[test]
fn a_name_written_on_only_one_arm_falls_back_to_the_state() {
    // The twin. `if (c) x = 1; y = x;`, one path writes `x` and the
    // other does not, so the merge's remaining case is the base rail,
    // the value `x` had when the transition began. Falling back to the
    // written arm instead would make the `else` path see a write it never
    // performed.
    let d = parse(
        "( block 0 ( always_comb ( ls ( if top.c ( := top.x 1'b1 ) ( noop ) ) \
             ( := top.y top.x ) ) ) ) \
             ( inputs top.c[0] ) ( declared top.x[0] top.y[0] ) \
             ( atomic 0 1 2 3 4 5 )",
    );
    let smv = encode(&d).expect("encodable");
    let merged = define_line(&smv, "p0$m4$top$x$val");
    assert!(
        merged.contains("p0$q2$top$x$val"),
        "the writing arm is an operand:\n{merged}"
    );
    assert!(
        merged.contains("TRUE : top$x$val"),
        "the other arm wrote nothing, so its value is the state's:\n{merged}"
    );
}

#[test]
fn the_run_s_result_merges_every_place_it_can_stop() {
    // The exit merge, and the reason `RailView::Staged` has no "final"
    // position: `x = 1; #1; x = 0;` can stop at the delay or at the end
    // of the body, and the two leave `x` at different values. The result
    // `emit_relation` consumes has to be a case over both, guarded by
    // where the run actually stopped, one arm alone is a verdict about a
    // design that always parks in the same place.
    let d = parse(
        "( block 0 ( initial ( ls ( := top.x 1'b1 ) \
             ( delay 1 ( := top.x 1'b0 ) ) ) ) ) \
             ( declared top.x[0] ) ( atomic 0 1 2 3 )",
    );
    let smv = encode(&d).expect("encodable");
    let result = define_line(&smv, "p0$a$top$x$val");
    assert!(
        result.contains("p0$q1$top$x$val") && result.contains("p0$q3$top$x$val"),
        "both stopping places contribute:\n{result}"
    );
    assert!(
        result.contains("TRUE : top$x$val"),
        "a transition that did not fire the run leaves `x` alone:\n{result}"
    );
    // The two arms are the delay at 2 and the terminator at 3, and they
    // are told apart by which position the run reached.
    assert!(
        result.matches(" : ").count() == 3,
        "two exits plus the fall-back:\n{result}"
    );
}

#[test]
fn a_position_reachable_at_two_depths_is_emitted_once() {
    // The term the positional chain exists to remove. `if (c) x = 1; else
    // begin y = 1; z = 1; end w = 1;`: the join is three steps from the branch
    // on one arm and two on the other, so a stage-indexed chain emitted it at
    // both stage 2 and stage 3. Positionally there is one node, whichever path
    // lengths reach it, and the merge is over predecessors rather than depths.
    let d = parse(
        "( block 0 ( always_comb ( ls ( if top.c ( := top.x 1'b1 ) \
             ( ls ( := top.y 1'b1 ) ( := top.z 1'b1 ) ) ) ( := top.w 1'b1 ) ) ) ) \
             ( inputs top.c[0] ) ( declared top.x[0] top.y[0] top.z[0] top.w[0] ) \
             ( atomic 0 1 2 3 4 5 6 )",
    );
    let smv = encode(&d).expect("encodable");
    // 1 = branch, 2 = then (`x`), 3,4 = else (`y`, `z`), 5 = `w`, 6 = wait.
    assert_eq!(
        smv.matches("p0$q5$top$w$val := ").count(),
        1,
        "the reconvergence point is emitted once:\n{smv}"
    );
    // Two ways in, one define. The else arm reaches it a step later than
    // the then arm, and the `live` of its last position is the same
    // predicate as its first's, an edge taken unconditionally is not a
    // new name, so the merge is over the two arms, not four depths.
    let live5 = define_line(&smv, "p0$q5$live");
    assert_eq!(live5, "p0$q5$live := (p0$q2$live | p0$q3$live);");
    assert!(
        !has_define(&smv, "p0$q4$live"),
        "an unconditional step is not a new liveness predicate:\n{smv}"
    );
}

#[test]
fn an_nba_only_target_names_only_its_queued_rails() {
    // The split is per rail, not per variable: a queued write touches
    // `$nba_*` and never `$val`, so naming `$val` for it would be a rail
    // the run cannot have produced.
    let d = parse(
        "( block 0 ( initial ( ls ( <= top.q top.d ) ( := top.r 1'b1 ) ) ) ) \
             ( inputs top.d[0] ) ( declared top.q[0] top.r[0] ) \
             ( atomic 0 1 2 )",
    );
    let smv = encode(&d).expect("encodable");
    // Position 1 queues `q`, position 2 writes `r`, and the merged result
    // carries one half of each.
    for (slot, name) in [("q1", "top$q"), ("a", "top$q")] {
        assert!(has_define(&smv, &format!("p0${slot}${name}$nba_val")));
        assert!(has_define(&smv, &format!("p0${slot}${name}$nba_pending")));
        assert!(
            !has_define(&smv, &format!("p0${slot}${name}$val")),
            "`top.q` is never written immediately"
        );
    }
    for slot in ["q2", "a"] {
        assert!(has_define(&smv, &format!("p0${slot}$top$r$val")));
        assert!(
            !has_define(&smv, &format!("p0${slot}$top$r$nba_val")),
            "`top.r` is never queued"
        );
    }
}

#[test]
fn target_names_agree_with_what_the_emitter_writes() {
    // `atomic_writes` reads the written set off the syntax so the size
    // ceiling can consult it before a `Model` exists. That set decides
    // which rails are emitted, so it must be exactly what `targets`
    // produces, a name it misses is a rail a read cannot resolve.
    let d = d4_design();
    let m = Model::build(&d).expect("encodable");
    let lhs = Expression::Concat(vec![
        Expression::Select {
            min: num(1),
            max: num(0),
            value: Box::new(Expression::Var("top.x".into())),
        },
        Expression::Var("top.a".into()),
    ]);
    let rhs = Expression::Var("top.d".into());
    let emitted: BTreeSet<String> = m
        .assignment_writes(&lhs, &rhs, false, &m.cur)
        .expect("lowerable")
        .into_iter()
        .map(|(n, _, _)| n)
        .collect();
    let mut syntactic = BTreeSet::new();
    target_names(&lhs, &mut syntactic);
    assert_eq!(emitted, syntactic);
}
