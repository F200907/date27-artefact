//! Assignment targets at word level: part-select splicing, concatenation
//! targets, the mask a queued write applies to `y` rather than `x`, and how a
//! splice base resolves under a staged view. Spec for `Model::targets` and
//! `Model::base_rails` — all of it `EXT(words)`.

use super::*;

#[test]
fn a_part_select_target_splices_only_its_own_bits() {
    // `x[2:1] = d` on a 4-bit `x` is a read-modify-write: bit 3 and bit 0
    // must come back from the target's current word, and only bits 2:1 from
    // the right-hand side.
    let d = d4_design();
    let m = Model::build(&d).expect("encodable");
    let lhs = Expression::Select {
        min: num(2),
        max: num(1),
        value: Box::new(Expression::Var("top.x".into())),
    };
    let rhs = Expression::Var("top.d".into());
    let writes = m
        .assignment_writes(&lhs, &rhs, false, &m.cur)
        .expect("encodable");
    assert_eq!(writes.len(), 1);
    let (name, val, kwn) = &writes[0];
    assert_eq!(name, "top.x");
    let untouched_hi = val.find("(top$x$val)[3:3]").expect(val);
    let piece = val.find("top$d$val").expect(val);
    let untouched_lo = val.find("(top$x$val)[0:0]").expect(val);
    assert!(
        untouched_hi < piece && piece < untouched_lo,
        "expected `x[3] :: d :: x[0]`, got {val}"
    );
    assert!(kwn.contains("(top$x$kwn)[3:3]") && kwn.contains("(top$x$kwn)[0:0]"));
    // An immediate write splices into `x`, never into the `y` slot.
    assert!(!val.contains("nba"), "{val}");

    // Boundary case: `x[3:1]` has no bits above it, so only bit 0 survives.
    let lhs = Expression::Select {
        min: num(3),
        max: num(1),
        value: Box::new(Expression::Var("top.x".into())),
    };
    let writes = m
        .assignment_writes(&lhs, &rhs, false, &m.cur)
        .expect("encodable");
    let (_, val, _) = &writes[0];
    assert!(val.contains("(top$x$val)[0:0]"), "{val}");
    assert!(!val.contains("[3:3]"), "nothing above bit 3 to keep: {val}");
}

#[test]
fn a_concat_target_produces_one_write_per_member() {
    // `{a, b} = x` splits the 4-bit source: `a` (the leading member) takes
    // the high half, `b` the low half, both in the same micro-step.
    let d = d4_design();
    let m = Model::build(&d).expect("encodable");
    let lhs = Expression::Concat(vec![
        Expression::Var("top.a".into()),
        Expression::Var("top.b".into()),
    ]);
    let writes = m
        .assignment_writes(&lhs, &Expression::Var("top.x".into()), false, &m.cur)
        .expect("encodable");
    assert_eq!(writes.len(), 2, "one whole-word write per member");
    assert_eq!(writes[0].0, "top.a");
    assert!(writes[0].1.contains("[3:2]"), "{}", writes[0].1);
    assert_eq!(writes[1].0, "top.b");
    assert!(writes[1].1.contains("[1:0]"), "{}", writes[1].1);
    // The same variable twice over the same bits would need a driver
    // resolution the IR has no model for, so it is refused rather than
    // resolved by arm order. Disjoint windows do compose — see
    // `one_variable_twice_in_a_target_is_folded_when_the_windows_are_disjoint`.
    let dup = Expression::Concat(vec![
        Expression::Var("top.a".into()),
        Expression::Var("top.a".into()),
    ]);
    assert!(
        m.assignment_writes(&dup, &Expression::Var("top.x".into()), false, &m.cur)
            .is_err()
    );
}

/// `( select hi lo … )` around a target, innermost first.
fn sel(hi: usize, lo: usize, inner: Expression) -> Expression {
    Expression::Select {
        min: num(hi),
        max: num(lo),
        value: Box::new(inner),
    }
}

#[test]
fn a_nested_constant_part_select_target_flattens_onto_its_variable() {
    // `( select 0 0 ( select 15 12 top.w ) )` is `w[12]`: the outer window is
    // read positionally off the inner one, so it lands at the inner window's
    // low bit. The write-side mirror of `lower_select`, which slices the
    // *lowered* inner word.
    let d = parse("( inputs ) ( declared top.w[16] top.db[32] top.d[4] )");
    let m = Model::build(&d).expect("encodable");
    let writes = m
        .assignment_writes(
            &sel(0, 0, sel(15, 12, Expression::Var("top.w".into()))),
            &Expression::Var("top.d".into()),
            false,
            &m.cur,
        )
        .expect("encodable");
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].0, "top.w");
    let val = &writes[0].1;
    assert!(val.contains("[15:13]") && val.contains("[11:0]"), "{val}");

    // Three levels, `inout4.v`'s own shape: bits 23:20 of `db[31:8]` are
    // `db`'s 31:28, and the outermost `3:0` keeps all four.
    let writes = m
        .assignment_writes(
            &sel(
                3,
                0,
                sel(23, 20, sel(31, 8, Expression::Var("top.db".into()))),
            ),
            &Expression::Var("top.d".into()),
            false,
            &m.cur,
        )
        .expect("encodable");
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].0, "top.db");
    let val = &writes[0].1;
    assert!(
        val.contains("[27:0]"),
        "expected `db[31:28]` written: {val}"
    );
    assert!(!val.contains("[31:"), "nothing above bit 31 to keep: {val}");
}

#[test]
fn a_nested_target_window_is_clipped_to_the_window_it_sits_in() {
    // 11.5.1 drops out-of-range bits rather than refusing, and the clip is per
    // level: `w[7:4]` holds 4 bits, so `[7:0]` of it writes only `w[7:4]` —
    // clipping against the *variable* width alone would reach `w[11]`.
    let d = parse("( inputs ) ( declared top.w[16] top.d[4] )");
    let m = Model::build(&d).expect("encodable");
    let w = || Expression::Var("top.w".into());
    let writes = m
        .assignment_writes(
            &sel(7, 0, sel(7, 4, w())),
            &Expression::Var("top.d".into()),
            false,
            &m.cur,
        )
        .expect("encodable");
    assert_eq!(writes.len(), 1);
    let val = &writes[0].1;
    assert!(val.contains("[15:8]") && val.contains("[3:0]"), "{val}");

    // Wholly above the inner window: nothing is written, the word is its base.
    let writes = m
        .assignment_writes(
            &sel(9, 8, sel(7, 4, w())),
            &Expression::Var("top.d".into()),
            false,
            &m.cur,
        )
        .expect("encodable");
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].1, m.base_rails("top.w", false, &m.cur).0);
}

#[test]
fn one_variable_twice_in_a_target_is_folded_when_the_windows_are_disjoint() {
    // `pr1478121.v`: `.Q({q[0], q[1]})` is a bit swap, two writes to disjoint
    // bits of one rail. Each member splices into what the previous member
    // wrote, not into the base, so neither clobbers the other.
    let d = parse("( inputs ) ( declared top.q[2] top.d[2] )");
    let m = Model::build(&d).expect("encodable");
    let q = |i: usize| sel(i, i, Expression::Var("top.q".into()));
    let writes = m
        .assignment_writes(
            &Expression::Concat(vec![q(0), q(1)]),
            &Expression::Var("top.d".into()),
            false,
            &m.cur,
        )
        .expect("encodable");
    assert_eq!(writes.len(), 1, "one whole-word write for one rail");
    assert_eq!(writes[0].0, "top.q");
    // `q[1]` takes the source's bit 0 and `q[0]` its bit 1 — the swap. The
    // outer splice is the second member's, so bit 1 comes first.
    let val = &writes[0].1;
    let one = val.find("[0:0]").expect(val);
    let zero = val.find("[1:1]").expect(val);
    assert!(one < zero, "expected `d[0] :: d[1]`, got {val}");

    // Overlapping windows are a different question — two values for one bit,
    // with no order the IR fixes — and stay refused.
    for lhs in [
        Expression::Concat(vec![
            Expression::Var("top.q".into()),
            Expression::Var("top.q".into()),
        ]),
        Expression::Concat(vec![sel(1, 0, Expression::Var("top.q".into())), q(0)]),
    ] {
        assert!(
            m.assignment_writes(&lhs, &Expression::Var("top.d".into()), false, &m.cur)
                .is_err()
        );
    }
}

#[test]
fn a_zero_width_member_of_a_concat_target_takes_no_bits() {
    // 11.4.12.1 on the write side: `{{0{1'b1}}, a, b} = x` consumes the same
    // 4 bits as `{a, b} = x`, and the zero replication produces no write.
    let d = d4_design();
    let m = Model::build(&d).expect("encodable");
    let lhs = Expression::Concat(vec![
        Expression::Concat(vec![]),
        Expression::Var("top.a".into()),
        Expression::Concat(vec![]),
        Expression::Var("top.b".into()),
    ]);
    let writes = m
        .assignment_writes(&lhs, &Expression::Var("top.x".into()), false, &m.cur)
        .expect("encodable");
    assert_eq!(writes.len(), 2);
    assert_eq!(writes[0].0, "top.a");
    assert!(writes[0].1.contains("[3:2]"), "{}", writes[0].1);
    assert_eq!(writes[1].0, "top.b");
    assert!(writes[1].1.contains("[1:0]"), "{}", writes[1].1);

    // A target with no bits at all is still refused: there is nothing to fit
    // the right-hand side to.
    let empty = Expression::Concat(vec![Expression::Concat(vec![])]);
    assert!(
        m.assignment_writes(&empty, &Expression::Var("top.x".into()), false, &m.cur)
            .is_err()
    );
}

#[test]
fn a_queued_part_select_write_masks_the_nba_slot_not_the_value() {
    // `x[2:1] <= d` is a read-modify-write of `y(x)`, not of `x`,
    // the bits it does not write come from the pending NBA slot (falling
    // back to `x` only when nothing is queued), so two NBAs to disjoint
    // fields of the same variable in one region do not clobber each other.
    let d = d4_design();
    let m = Model::build(&d).expect("encodable");
    let lhs = Expression::Select {
        min: num(2),
        max: num(1),
        value: Box::new(Expression::Var("top.x".into())),
    };
    let rhs = Expression::Var("top.d".into());
    let (_, val, kwn) = m
        .assignment_writes(&lhs, &rhs, true, &m.cur)
        .expect("encodable")
        .remove(0);
    assert!(
        val.contains("case top$x$nba_pending : top$x$nba_val; TRUE : top$x$val;"),
        "the base of a queued masked write is the `y` slot: {val}"
    );
    assert!(
        kwn.contains("case top$x$nba_pending : top$x$nba_kwn; TRUE : top$x$kwn;"),
        "{kwn}"
    );
    // A whole-variable NBA overwrites the slot outright, no mask needed.
    let (_, whole, _) = m
        .assignment_writes(&Expression::Var("top.x".into()), &rhs, true, &m.cur)
        .expect("encodable")
        .remove(0);
    assert!(!whole.contains("nba"), "{whole}");

    // In the emitted module the queued write lands in the `y` slot's define
    // and leaves the value word's define alone.
    let smv = encode(&parse(
        "( block 0 ( always_ff ( event ( ( posedge top.clk ) ) \
             ( <= ( select 32'sb10 32'sb1 top.x ) top.d ) ) ) )
             ( inputs top.clk[0] top.d[4] ) ( declared top.x[4] )",
    ))
    .expect("encodable");
    assert!(
        define_line(&smv, "top$x$nba_new_val").contains("top$d$val"),
        "the NBA feeds the `y` slot"
    );
    assert!(
        !define_line(&smv, "top$x$new_val").contains("top$d$val"),
        "an NBA must not write `x` in the same micro-step"
    );
    assert!(
        define_line(&smv, "top$x$nba_new_pending").contains("(sched = p0 & p0$pc = 2) : TRUE"),
        "queuing sets `x ∈ dom(y)`"
    );
}

#[test]
fn base_rails_under_a_staged_view_names_the_reaching_definition() {
    // `base_rails` under `Staged` must resolve through the same
    // reaching definitions reads do, so a splice inside a composed atomic
    // run reads the value the run has produced, never the live `$val`.
    let d = d4_design();
    let m = Model::build(&d).expect("encodable");
    let view = RailView::Staged { proc: 3, at: 4 };
    let defs = Rc::new(StagedDefs::default());
    defs.push(Rail::Val, "top$x", "p3$q1$top$x".to_string());
    defs.push(Rail::Nba, "top$x", "p3$q1$top$x".to_string());
    let ctx = m.cur.clone().with_view(view).with_staged(&defs);

    let (val, kwn) = m.base_rails("top.x", false, &ctx);
    assert_eq!(val, "p3$q1$top$x$val");
    assert_eq!(kwn, "p3$q1$top$x$kwn");

    let (val, kwn) = m.base_rails("top.x", true, &ctx);
    assert_eq!(
        val,
        "(case p3$q1$top$x$nba_pending : p3$q1$top$x$nba_val; TRUE : p3$q1$top$x$val; esac)"
    );
    assert_eq!(
        kwn,
        "(case p3$q1$top$x$nba_pending : p3$q1$top$x$nba_kwn; TRUE : p3$q1$top$x$kwn; esac)"
    );
}

#[test]
fn base_rails_resolve_per_rail_against_the_reaching_definition() {
    // The splice base follows the same rule as a read, per rail half. A
    // run that has only queued `top.x` has a `$nba_*` definition and no
    // `$val` one, so the `TRUE :` arm, the fall-back to the immediate
    // value, has to name the live `top$x$val`, which the run never
    // touched.
    let d = d4_design();
    let m = Model::build(&d).expect("encodable");
    let view = RailView::Staged { proc: 3, at: 4 };
    let defs = Rc::new(StagedDefs::default());
    defs.push(Rail::Nba, "top$x", "p3$q1$top$x".to_string());
    let ctx = m.cur.clone().with_view(view).with_staged(&defs);

    let (val, _) = m.base_rails("top.x", false, &ctx);
    assert_eq!(val, "top$x$val", "no immediate write, so no staged `$val`");

    let (val, _) = m.base_rails("top.x", true, &ctx);
    assert_eq!(
        val,
        "(case p3$q1$top$x$nba_pending : p3$q1$top$x$nba_val; TRUE : top$x$val; esac)"
    );

    // And a name with no definition at all collapses entirely.
    let (val, kwn) = m.base_rails("top.a", false, &ctx);
    assert_eq!(val, "top$a$val");
    assert_eq!(kwn, "top$a$kwn");
}
