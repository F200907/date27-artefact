//! `σ` and `σ₀`: what the `VAR` block declares and what `INIT` pins it to,
//! plus the widths every declaration is sized by. Spec for `model/state.rs`.

use super::*;

#[test]
fn width_array_is_bit_width() {
    assert_eq!(
        word_width(&Variable::Sized {
            name: "top.x".into(),
            size: 4
        }),
        4
    );
}

#[test]
fn width_zero_array_is_scalar() {
    // sv2vs emits scalars as `[0]`; that is 1 bit, not 0.
    assert_eq!(
        word_width(&Variable::Sized {
            name: "top.clk".into(),
            size: 0
        }),
        1
    );
}

#[test]
fn width_bare_scalar_is_one() {
    assert_eq!(word_width(&Variable::Scalar("main.v".into())), 1);
}

/// sv2vs spelled a scalar `[0]` until 2026-08-03 and now spells it `[1]`;
/// both must mean one bit, so old IR keeps encoding to the same SMV.
#[test]
fn width_zero_is_read_as_one() {
    let zero = Variable::Sized {
        name: "main.v".into(),
        size: 0,
    };
    let one = Variable::Sized {
        name: "main.v".into(),
        size: 1,
    };
    assert_eq!(word_width(&zero), word_width(&one));
}

#[test]
fn dots_are_mangled_to_dollars() {
    assert_eq!(mangle("top.sub.x"), "top$sub$x");
}

#[test]
fn declared_variable_emits_full_dual_rail_state() {
    let mut d = Design::new();
    d.declared.push(Variable::Sized {
        name: "top.x".into(),
        size: 4,
    });
    let smv = encode(&d).expect("encodable");
    assert!(smv.contains("MODULE main"));
    assert!(smv.contains("VAR"));
    assert!(smv.contains("top$x$val : unsigned word[4];"));
    assert!(smv.contains("top$x$kwn : unsigned word[4];"));
    assert!(smv.contains("top$x$prev_val : unsigned word[4];"));
    assert!(smv.contains("top$x$prev_kwn : unsigned word[4];"));
    assert!(smv.contains("top$x$nba_pending : boolean;"));
}

#[test]
fn nba_slot_is_a_single_pending_triple() {
    // The slot is exactly the paper's `y`: one `(val, kwn, pending)`
    // triple per variable, last-write-wins.
    let mut d = Design::new();
    d.declared.push(Variable::Sized {
        name: "top.x".into(),
        size: 4,
    });
    let smv = encode(&d).expect("encodable");
    assert!(smv.contains("top$x$nba_val : unsigned word[4];"));
    assert!(smv.contains("top$x$nba_kwn : unsigned word[4];"));
    assert!(smv.contains("top$x$nba_pending : boolean;"));
    // Exactly one slot, not a family of snapshots.
    for gone in ["nba_base", "nba_first", "nba_last"] {
        assert!(
            !smv.contains(gone),
            "the removed {gone} refinement is back in:\n{smv}"
        );
    }
    assert_eq!(
        var_declarations(&smv, "top$x$nba_val").len(),
        1,
        "one `y` slot per variable"
    );
}

#[test]
fn scalar_variable_is_width_one() {
    let mut d = Design::new();
    d.declared.push(Variable::Sized {
        name: "top.clk".into(),
        size: 0,
    });
    let smv = encode(&d).expect("encodable");
    assert!(smv.contains("top$clk$val : unsigned word[1];"));
}

#[test]
fn declared_and_input_same_name_emitted_once() {
    // A name in both trailers is one variable, so it must be declared once.
    let mut d = Design::new();
    d.declared.push(Variable::Scalar("top.a".into()));
    d.inputs.push(Variable::Scalar("top.a".into()));
    let smv = encode(&d).expect("encodable");
    assert_eq!(
        var_declarations(&smv, "top$a$val"),
        vec!["top$a$val : unsigned word[1];"],
        "exactly one VAR declaration in:\n{smv}"
    );
    for suffix in [
        "kwn",
        "prev_val",
        "prev_kwn",
        "nba_val",
        "nba_kwn",
        "nba_pending",
    ] {
        assert_eq!(
            var_declarations(&smv, &format!("top$a${suffix}")).len(),
            1,
            "duplicate declaration of top$a${suffix}"
        );
    }
}

#[test]
fn each_block_gets_a_process_flag() {
    // pc is the finite `1..K` of the flattened body, never an unbounded
    // `integer` (needed for `step_{l,i}` as a `case`). A one-instruction
    // body still gets `1..2`: nuXmv folds a single-value var to a constant
    // and refuses to assign it (see `ProcInfo::pc_bound`).
    let mut d = Design::new();
    d.blocks.push(Block::Initial {
        label: Label::from([0]),
        stmt: Statement::Skip,
    });
    d.blocks.push(Block::Procedural {
        label: Label::from([1]),
        kind: ProceduralKind::AlwaysFf,
        stmt: Statement::Skip,
    });
    let smv = encode(&d).expect("encodable");
    assert!(smv.contains("p0$flag : {ready, wait_update, wait_event, delayed, finished};"));
    assert!(
        smv.contains("p0$pc : 1..2;"),
        "expected a finite pc domain in:\n{smv}"
    );
    assert!(!smv.contains("p0$pc : integer"));
    assert!(smv.contains("p1$flag :"));
    assert!(smv.contains("p1$pc : 1..2;"));
}

#[test]
fn global_time_is_declared() {
    // `t` is bounded, not `integer`, and `time` stutters at the bound.
    // The bound lives in `t$new`'s guard; the type is a word wide enough
    // to hold it, never a `0..N` range.
    let smv = encode(&Design::new()).expect("encodable");
    assert!(
        smv.contains("t : unsigned word[6];"),
        "expected the time floor as a 6-bit word (TIME_BOUND = {TIME_BOUND}) in:\n{smv}"
    );
    assert!(!smv.contains("t : integer"));
    assert!(
        !smv.contains("t : 0.."),
        "the range encoding came back:\n{smv}"
    );
    assert!(
        define_line(&smv, "t$new").contains(&format!("t < 0ud6_{TIME_BOUND}")),
        "the bound must survive as the guard:\n{smv}"
    );
}

#[test]
fn the_time_word_is_wide_enough_that_a_deadline_cannot_wrap() {
    // The width's one soundness obligation. A `0..N` range clamps where a word
    // wraps, so the width has to cover the largest value either `t` or a
    // `p$deadline` can take, and the largest is a deadline, `t + d` at
    // `t = time_bound` and the design's longest single delay.
    //
    // Here the chain is 60 + 90 = 150 and the longest single delay is 90,
    // so a deadline reaches 240: 8 bits. At 7 (enough for `t` alone, which
    // stops at 150) that deadline would wrap to 240 - 128 = 112 and wake
    // the process early, silently, and in the past.
    let smv = encode(&parse(
        "( block 0 ( initial ( delay 60 ( delay 90 ( := top.r 1'b1 ) ) ) ) )\n\
             ( inputs )\n\
             ( declared top.r[1] )\n",
    ))
    .expect("encodable");
    assert!(
        smv.contains("t : unsigned word[8];") && smv.contains("p0$deadline : unsigned word[8];"),
        "expected 150 + 90 = 240 to fit, in 8 bits, in:\n{smv}"
    );
    // `t` and the deadline are one type, because rule Time compares them.
    let decls: Vec<&str> = smv
        .lines()
        .filter(|l| l.contains("$deadline :") || l.trim_start().starts_with("t :"))
        .collect();
    assert!(
        decls.iter().all(|l| l.contains("unsigned word[8]")),
        "`t` and every deadline must share one width:\n{decls:?}"
    );
}

#[test]
fn global_time_reaches_a_delay_past_the_floor() {
    // A stimulus that schedules work at t = 85 needs a clock that can
    // count to 85. At the bare `TIME_BOUND` floor `t` stutters at 32, the
    // process waits on a deadline that never arrives, and the statement
    // after the delay is unreachable at every `k`: how six corpus files
    // after the delay is unreachable at every `k`.
    let smv = encode(&parse(
        "( block 0 ( initial ( delay 85 ( := top.r 1'b1 ) ) ) )\n\
             ( inputs )\n\
             ( declared top.r[1] )\n",
    ))
    .expect("encodable");
    // a deadline reaches t + 85 = 170, so 8 bits, and the guard is what
    // stops `t` at 85.
    assert!(
        smv.contains("t : unsigned word[8];"),
        "expected a word wide enough for the design's own delay in:\n{smv}"
    );
    assert!(
        define_line(&smv, "t$new").contains("t < 0ud8_85"),
        "expected the time bound to reach the design's own delay in:\n{smv}"
    );
}

#[test]
fn the_time_bound_is_the_longest_chain_not_the_largest_delay() {
    // Two delays in sequence reach 30 + 40 = 70, so the bound is the sum
    // along the process, not `max_delay` (40), which would leave the
    // second delay parked forever.
    let smv = encode(&parse(
        "( block 0 ( initial ( delay 30 ( delay 40 ( := top.r 1'b1 ) ) ) ) )\n\
             ( inputs )\n\
             ( declared top.r[1] )\n",
    ))
    .expect("encodable");
    assert!(
        define_line(&smv, "t$new").contains("t < 0ud7_70"),
        "expected 30 + 40 = 70 in:\n{smv}"
    );
}

#[test]
fn assertion_accumulator_is_declared() {
    // Paper's `a`: stateful ghost state, so a `boolean` VAR, not a DEFINE.
    let smv = encode(&Design::new()).expect("encodable");
    assert!(
        smv.contains("a : boolean;"),
        "missing accumulator in:\n{smv}"
    );
}

#[test]
fn init_starts_accumulator_unset() {
    // INIT pins t = 0 and a = FALSE (paper `a = ⊥`).
    let init = emit_init(&Design::new());
    assert!(init.contains("INIT"));
    assert!(init.contains("t = 0"));
    assert!(init.contains("a = FALSE"));
}

#[test]
fn invarspec_is_single_accumulator_safety_property() {
    // One invariant for the whole design, not one lifted `G(quiescent -> e)`
    // per assert.
    let inv = emit_invarspec(&Design::new());
    assert!(inv.contains("INVARSPEC"));
    assert!(inv.contains("!a"), "expected `!a`, got: {inv}");
    assert!(!inv.contains("LTLSPEC"));
}

#[test]
fn ltlspec_seam_is_empty_today() {
    // Seam for future general-LTL safety specs; emits nothing yet.
    assert_eq!(emit_ltlspec(&Design::new()), "");
}

// --- the initial state --------------------------------------------------

#[test]
fn init_pins_a_variable_with_an_init_trailer() {
    // `( init v e )` is the paper's `σ₀(v) = e`.
    let init = emit_init(&parse(
        "( inputs ) ( declared top.x[0] ) ( init top.x[0] 1'b1 )",
    ));
    assert!(init.contains("top$x$val = 0ub1_1"), "{init}");
    assert!(init.contains("top$x$kwn = 0ub1_1"), "{init}");
}

#[test]
fn an_uninitialised_declared_variable_starts_all_x() {
    // No trailer -> every bit is x (`kwn = 0`), with `val = 0` so the rails
    // stay canonical.
    let init = emit_init(&parse("( inputs ) ( declared top.y[4] )"));
    assert!(init.contains("top$y$kwn = 0ub4_0000"), "{init}");
    assert!(init.contains("top$y$val = 0ub4_0000"), "{init}");
}

#[test]
fn a_free_input_gets_no_init_constraint() {
    // The environment is chosen freely in every transition, the
    // initial state included, so `INIT` says nothing about its value.
    let init = emit_init(&parse("( inputs top.c[0] ) ( declared top.y[0] )"));
    let pinned = |v: &str| {
        init.lines()
            .map(str::trim)
            .any(|l| l.starts_with(&format!("{v} = ")))
    };
    assert!(!pinned("top$c$val"), "a free input must stay free:\n{init}");
    assert!(!pinned("top$c$kwn"), "{init}");
    // Its snapshot is still pinned, so σ₀ shows no spurious edge.
    assert!(init.contains("top$c$prev_val = top$c$val"), "{init}");
    assert!(init.contains("top$c$nba_pending = FALSE"), "{init}");
    // The declared variable next to it is pinned (all-x).
    assert!(pinned("top$y$kwn"), "{init}");
}

#[test]
fn init_starts_every_process_ready_at_position_one() {
    // `σ₀` has `t = 0`, `a = ⊥`, `y = ∅`, every process ready at pc 1.
    let init = emit_init(&parse(
        "( block 0 ( always_ff ( event ( ( posedge top.clk ) ) ( <= top.q 1'b0 ) ) ) )
             ( block 1 ( always_comb ( := top.n top.q ) ) )
             ( inputs top.clk[0] ) ( declared top.q[0] top.n[0] )",
    ));
    for i in 0..2 {
        assert!(init.contains(&format!("p{i}$flag = ready")), "{init}");
        assert!(init.contains(&format!("p{i}$pc = 1")), "{init}");
        assert!(init.contains(&format!("p{i}$deadline = 0")), "{init}");
    }
    assert!(init.contains("top$q$nba_pending = FALSE"), "y = ∅:\n{init}");
}
