//! Flattening a body into positions, including the three native loop heads and
//! the back edge they need. Spec for `flatten.rs`.

use super::*;

// --- body flattening ----------------------------------------------------

#[test]
fn flattener_places_a_branch_before_its_two_arms() {
    // Branch owns the entry position; arms follow in source order
    // (then_pc/else_pc = 2, 3) and both leave the body open as exit holes.
    let stmt = Statement::IfThenElse {
        cond: Expression::Var("top.c".into()),
        then_branch: Box::new(blocking("top.y", 1)),
        else_branch: Box::new(blocking("top.y", 0)),
    };
    let mut f = Flattener::new();
    let (entry, holes) = f.place(&stmt).expect("flattenable");
    assert_eq!(entry, 1, "the first statement placed owns position 1");
    assert_eq!(f.instrs.len(), 3);
    match &f.instrs[0] {
        Instr::Branch {
            then_pc, else_pc, ..
        } => assert_eq!((*then_pc, *else_pc), (2, 3)),
        other => panic!("expected a branch at position 1, got {other:?}"),
    }
    // 0-based slots of the two arms: both still unpatched.
    assert_eq!(holes, vec![1, 2]);
}

#[test]
fn flattener_chains_a_statement_list_in_source_order() {
    // `ls` is pure sequencing: each statement's successor is the next
    // position, and only the last one is left open.
    let stmt = Statement::List(vec![
        blocking("top.x", 1),
        blocking("top.y", 1),
        blocking("top.z", 1),
    ]);
    let mut f = Flattener::new();
    let (entry, holes) = f.place(&stmt).expect("flattenable");
    assert_eq!(entry, 1);
    assert_eq!(f.instrs[0].successor(), 2);
    assert_eq!(f.instrs[1].successor(), 3);
    assert_eq!(f.instrs[2].successor(), 0, "the tail is still an exit hole");
    assert_eq!(holes, vec![2]);
}

// --- native loops: the back edge --------------------------------------

#[test]
fn flattener_points_a_while_body_back_at_its_guard() {
    // `( while c S )` is the guard, the body, and the exit, and the body's
    // exit hole is patched backwards to the guard rather than forwards.
    let stmt = Statement::While {
        cond: Expression::Var("top.c".into()),
        body: Box::new(blocking("top.y", 1)),
    };
    let mut f = Flattener::new();
    let (entry, holes) = f.place(&stmt).expect("flattenable");
    assert_eq!(entry, 1, "the guard owns the loop's entry position");
    assert_eq!(f.instrs.len(), 3);
    match &f.instrs[0] {
        Instr::Branch {
            then_pc, else_pc, ..
        } => assert_eq!((*then_pc, *else_pc), (2, 3), "taken -> body, else -> exit"),
        other => panic!("expected a guard at position 1, got {other:?}"),
    }
    assert_eq!(f.instrs[1].successor(), 1, "the body re-tests the guard");
    assert_eq!(holes, vec![2], "only the exit is left open");
}

#[test]
fn flattener_puts_a_dowhile_guard_after_its_body() {
    // LRM 12.7.5: the body runs before the first test, so the body owns the
    // entry and the guard's taken arm points back at it.
    let stmt = Statement::DoWhile {
        cond: Expression::Var("top.c".into()),
        body: Box::new(blocking("top.y", 1)),
    };
    let mut f = Flattener::new();
    let (entry, holes) = f.place(&stmt).expect("flattenable");
    assert_eq!(entry, 1, "the body owns the loop's entry position");
    assert_eq!(f.instrs.len(), 3);
    assert_eq!(f.instrs[0].successor(), 2, "the body falls into the guard");
    match &f.instrs[1] {
        Instr::Branch {
            then_pc, else_pc, ..
        } => assert_eq!((*then_pc, *else_pc), (1, 3), "taken -> body, else -> exit"),
        other => panic!("expected a guard at position 2, got {other:?}"),
    }
    assert_eq!(holes, vec![2]);
}

#[test]
fn flattener_closes_a_forever_body_on_itself() {
    // No guard, no exit position, and no exit hole: `forever` is a
    // terminator in the sense `( finish )` is.
    let stmt = Statement::Forever {
        body: Box::new(blocking("top.y", 1)),
    };
    let mut f = Flattener::new();
    let (entry, holes) = f.place(&stmt).expect("flattenable");
    assert_eq!(entry, 1);
    assert_eq!(f.instrs.len(), 1, "a forever costs no position of its own");
    assert_eq!(f.instrs[0].successor(), 1, "the body is its own successor");
    assert!(holes.is_empty(), "control never leaves a forever");
}

#[test]
fn a_statement_after_a_forever_is_placed_but_unreachable() {
    // The position is still allocated, so `( atomic ... )`'s indexing does not
    // shift, nothing simply ever branches to it. Same rule as `( finish )`.
    let stmt = Statement::List(vec![
        Statement::Forever {
            body: Box::new(blocking("top.y", 1)),
        },
        blocking("top.z", 1),
    ]);
    let mut f = Flattener::new();
    let (entry, holes) = f.place(&stmt).expect("flattenable");
    assert_eq!(entry, 1);
    assert_eq!(
        f.instrs.len(),
        2,
        "the dead statement still owns a position"
    );
    assert!(
        f.instrs.iter().all(|i| i.successor() != 2),
        "nothing reaches it"
    );
    assert_eq!(holes, vec![1], "the dead tail is the list's only open hole");
}

// sv2vs counts positions by hand to emit `( atomic <label> 1 ... n )`, and
// nothing cross-checks it against this flattener (`types.hpp`). Pinning the
// arithmetic here is what keeps the two in step: a `while` costs exactly what
// the else-less `( if c S )` it replaces costs, because the exit position is
// the same synthesised `Skip`.
#[test]
fn a_while_costs_the_same_positions_as_the_guarded_if_it_replaces() {
    let body = || {
        Box::new(Statement::List(vec![
            blocking("top.y", 1),
            blocking("top.z", 0),
        ]))
    };
    let guarded_stmt = Statement::IfThenElse {
        cond: Expression::Var("top.c".into()),
        then_branch: body(),
        else_branch: Box::new(Statement::Skip),
    };
    let looped_stmt = Statement::While {
        cond: Expression::Var("top.c".into()),
        body: body(),
    };
    let mut guarded = Flattener::new();
    guarded.place(&guarded_stmt).expect("flattenable");
    let mut looped = Flattener::new();
    looped.place(&looped_stmt).expect("flattenable");
    assert_eq!(looped.instrs.len(), guarded.instrs.len());
    assert_eq!(looped.instrs.len(), 4, "guard + two body statements + exit");
}

#[test]
fn a_forever_over_a_delay_parks_and_comes_back() {
    // The clock-generator shape every `forever` in the corpus actually has:
    // `forever #10 clk = ~clk;`. The delay parks the process, so time
    // advances and the loop is not a spin.
    let smv = encode(&parse(
        "( block 0 ( initial ( forever ( delay 10 ( := top.clk ( ~ top.clk ) ) ) ) ) )
         ( inputs ) ( declared top.clk[0] )",
    ))
    .expect("encodable");
    assert!(
        smv.contains("p0$pc : 1..2;"),
        "expected a 2-position body in:\n{smv}"
    );
}

#[test]
fn initial_body_ends_at_the_finished_sentinel() {
    // `next == 0` is the sentinel for end-of-`initial`; the process then
    // goes permanently `finished`.
    let stmt = Statement::List(vec![blocking("top.x", 1), blocking("top.y", 1)]);
    let body = Model::flatten(&stmt, ProcKind::Initial).expect("flattenable");
    assert_eq!(body.len(), 2);
    assert_eq!(body[1].successor(), 0, "an initial body does not wrap");

    let smv = encode(&parse(
        "( block 0 ( initial ( ls ( := top.x 1'b1 ) ( := top.y 1'b1 ) ) ) )
             ( inputs ) ( declared top.x[0] top.y[0] )",
    ))
    .expect("encodable");
    let flag = define_line(&smv, "p0$base_flag");
    assert!(flag.contains("p0$pc = 1 : ready;"));
    // The last position finishes through the per-position `case`'s own
    // fallback, so it contributes no arm: `finished` is already the frame, and
    // an arm restating it would be dead. Two-sided, because "no arm" is only
    // the right answer while the fallback still says `finished`.
    assert!(
        flag.contains("TRUE : finished;"),
        "the last position must finish the process: {flag}"
    );
    assert!(
        !flag.contains("p0$pc = 2 :"),
        "position 2 restates the fallback instead of falling through: {flag}"
    );
}

#[test]
fn always_body_wraps_back_to_position_one() {
    // An `always` body restarts at its entry, for `@(ee) S`, the event
    // control (rule Always).
    let stmt = Statement::Event {
        items: vec![crate::ast::EventItem {
            edge: Edge::Pos,
            expr: Expression::Var("top.clk".into()),
        }],
        stmt: Box::new(blocking("top.y", 1)),
    };
    let body = Model::flatten(&stmt, ProcKind::Always).expect("flattenable");
    assert_eq!(body.len(), 2);
    assert!(matches!(body[0], Instr::Wait { next: 2, .. }));
    assert_eq!(body[1].successor(), 1, "back to the event control");
}

#[test]
fn always_comb_gets_a_synthesised_trailing_level_wait() {
    // `always_comb y = a & b;` carries no `ee` in the IR, the block kind
    // is the sensitivity declaration, so one is synthesised: level
    // sensitivity on the names the body reads (never the target `y`).
    // Placed at the end with successor 1, which makes the block run
    // once at time 0 (IEEE 1800 9.2.2.2.2) and re-run on every change.
    let stmt = Statement::BlockingAssign {
        left: Expression::Var("top.y".into()),
        right: Expression::Binary {
            op: BinaryOp::BitAnd,
            left: Box::new(Expression::Var("top.a".into())),
            right: Box::new(Expression::Var("top.b".into())),
        },
    };
    let body = Model::flatten(&stmt, ProcKind::Comb).expect("flattenable");
    assert_eq!(body.len(), 2, "the assignment plus the synthesised wait");
    assert_eq!(body[0].successor(), 2, "the body falls into the wait");
    match &body[1] {
        Instr::Wait { items, next } => {
            assert_eq!(*next, 1, "waking resumes at the top of the body");
            let names: Vec<&str> = items
                .iter()
                .map(|i| match i {
                    Trig::Level(n) => n.as_str(),
                    other => panic!("expected level sensitivity, got {other:?}"),
                })
                .collect();
            assert_eq!(names, vec!["top.a", "top.b"], "read set only");
        }
        other => panic!("expected a trailing wait, got {other:?}"),
    }
    // The same body under a plain `always` gets no wait at all: it is the
    // declared kind, not the body's shape, that decides.
    let plain = Model::flatten(&stmt, ProcKind::Always).expect("flattenable");
    assert_eq!(plain.len(), 1, "no synthesised wait for `always`");
}

#[test]
fn pc_domain_is_the_flattened_body_length() {
    // `p$pc : 1..K`, K = flattened positions (3 assignments + wait).
    let smv = encode(&parse(
        "( block 0 ( always_comb ( ls ( := top.x top.c ) \
             ( := top.y top.c ) ( := top.z top.c ) ) ) )
             ( inputs top.c[0] ) ( declared top.x[0] top.y[0] top.z[0] )",
    ))
    .expect("encodable");
    assert!(smv.contains("p0$pc : 1..4;"), "expected 1..4 in:\n{smv}");
}
