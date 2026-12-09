//! Dual-rail lowering checked against the LRM by running nuXmv on it: the x
//! rules, the signed operators, `**`, the x/z split's Table 11-11 answers, and
//! 11.5.1's dynamic part-selects. Spec for `rails.rs` and `lower.rs`.
//!
//! These are the tests that would catch a lowering that typechecks and answers
//! the wrong thing, which is exactly what a text assertion cannot.

use super::*;

#[test]
fn every_operator_class_typechecks_in_nuxmv() {
    let vars: &[(&str, usize)] = &[("top.a", 4), ("top.b", 4), ("top.s", 2), ("top.c", 1)];
    let a = || Expression::Var("top.a".into());
    let b = || Expression::Var("top.b".into());
    let s = || Expression::Var("top.s".into());
    let c = || Expression::Var("top.c".into());
    let cases: Vec<Expression> = vec![
        bin(BinaryOp::Add, a(), b()),
        bin(BinaryOp::Sub, a(), b()),
        bin(BinaryOp::Times, a(), b()),
        bin(BinaryOp::Div, a(), b()),
        bin(BinaryOp::Mod, a(), b()),
        bin(BinaryOp::BitAnd, a(), b()),
        bin(BinaryOp::BitOr, a(), b()),
        bin(BinaryOp::Xor, a(), b()),
        bin(BinaryOp::LogicAnd, a(), c()),
        bin(BinaryOp::LogicOr, a(), c()),
        bin(BinaryOp::LeftShift, a(), s()),
        bin(BinaryOp::RightShift, a(), s()),
        bin(BinaryOp::Equal, a(), b()),
        bin(BinaryOp::NotEqual, a(), b()),
        bin(BinaryOp::CaseEqual, a(), b()),
        bin(BinaryOp::CaseNotEqual, a(), b()),
        bin(BinaryOp::LessThan, a(), b()),
        bin(BinaryOp::LessThanEqual, a(), b()),
        bin(BinaryOp::GreaterThan, a(), b()),
        bin(BinaryOp::GreaterThanEqual, a(), b()),
        un(UnaryOp::BitNot, a()),
        un(UnaryOp::Negate, a()),
        un(UnaryOp::LogicNot, a()),
        un(UnaryOp::ReduceAnd, a()),
        un(UnaryOp::ReduceOr, a()),
        un(UnaryOp::ReduceXor, a()),
        Expression::Concat(vec![a(), s()]),
        Expression::Conditional {
            cond: Box::new(c()),
            left: Box::new(a()),
            right: Box::new(b()),
        },
        Expression::Select {
            min: Box::new(Expression::Value(Value::Number(3))),
            max: Box::new(Expression::Value(Value::Number(1))),
            value: Box::new(a()),
        },
        // A wider literal forces the widening path through `::`.
        bin(BinaryOp::Add, a(), bv("11000011")),
        // A signed literal narrower than the other operand.
        bin(BinaryOp::BitOr, signed_bv("11"), a()),
    ];

    let mut model = String::from("MODULE main\nVAR\n");
    for (n, w) in vars {
        emit!(model, "  {}$val : unsigned word[{w}];", mangle(n));
        emit!(model, "  {}$kwn : unsigned word[{w}];", mangle(n));
    }
    let c = ctx(vars);
    let mut props = Vec::new();
    for (i, e) in cases.iter().enumerate() {
        let dr = lowered_in(e, &c);
        emit!(model, "DEFINE d{i}v := {};", dr.val);
        emit!(model, "DEFINE d{i}k := {};", dr.kwn);
        // Canonicality is an invariant of every lowered rail, so this both
        // type-checks the pair and asserts they agree on widths.
        props.push(format!("((d{i}v & d{i}k) = d{i}v)"));
    }
    model.push_str(&c.shared_defines());
    emit!(model, "INVARSPEC {};", props.join(" & "));
    assert_nuxmv_holds(&model);
}

#[test]
fn x_rules_evaluate_to_the_lrm_answers_in_nuxmv() {
    // (expression, expected val bits, expected kwn bits): every case is
    // constant, so nuXmv evaluates the emitted strings outright.
    let cases: Vec<(Expression, &str, &str)> = vec![
        // bitwise `&`: known-0 absorbs an x (bit 0), x survives elsewhere.
        (
            bin(BinaryOp::BitAnd, bv("1x0x"), bv("1100")),
            "1000",
            "1011",
        ),
        // bitwise `|`: known-1 absorbs an x (bit 2).
        (bin(BinaryOp::BitOr, bv("1x0x"), bv("1100")), "1100", "1110"),
        // `^` has no absorbing value.
        (bin(BinaryOp::Xor, bv("1x0x"), bv("1100")), "0000", "1010"),
        (un(UnaryOp::BitNot, bv("1x0x")), "0010", "1010"),
        // One x bit poisons the whole arithmetic result word.
        (bin(BinaryOp::Add, bv("1x0x"), bv("0001")), "0000", "0000"),
        (bin(BinaryOp::Add, bv("0011"), bv("0001")), "0100", "1111"),
        (un(UnaryOp::Negate, bv("0001")), "1111", "1111"),
        // divide by zero -> all x even with fully known operands.
        (bin(BinaryOp::Div, bv("0100"), bv("0000")), "0000", "0000"),
        (bin(BinaryOp::Div, bv("0110"), bv("0010")), "0011", "1111"),
        (bin(BinaryOp::Mod, bv("0111"), bv("0010")), "0001", "1111"),
        // `===` reads both rails and is always known.
        (bin(BinaryOp::CaseEqual, bv("1x0x"), bv("1x0x")), "1", "1"),
        (bin(BinaryOp::CaseEqual, bv("1x0x"), bv("1100")), "0", "1"),
        (
            bin(BinaryOp::CaseNotEqual, bv("1x0x"), bv("1x0x")),
            "0",
            "1",
        ),
        // `==` and the relationals yield x under any operand x.
        (bin(BinaryOp::Equal, bv("1x0x"), bv("1100")), "0", "0"),
        (bin(BinaryOp::Equal, bv("1100"), bv("1100")), "1", "1"),
        (bin(BinaryOp::LessThan, bv("0001"), bv("0010")), "1", "1"),
        (bin(BinaryOp::LessThan, bv("000x"), bv("0010")), "0", "0"),
        // shifts: known amount shifts positionally, vacated bits are known.
        (
            bin(BinaryOp::LeftShift, bv("0011"), bv("01")),
            "0110",
            "1111",
        ),
        (
            bin(BinaryOp::RightShift, bv("1x00"), bv("01")),
            "0100",
            "1101",
        ),
        // shift amount x -> whole result x.
        (
            bin(BinaryOp::LeftShift, bv("0011"), bv("x1")),
            "0000",
            "0000",
        ),
        // shifting by ≥ width is 0 in Verilog (and out of range for nuXmv,
        // hence the clamp).
        (
            bin(BinaryOp::LeftShift, bv("0011"), bv("1000")),
            "0000",
            "1111",
        ),
        // A width nuXmv's shift bound does not admit directly: 5 needs a
        // 3-bit amount and a 3-bit amount needs a 7-bit datum, so these run
        // through the widen-and-truncate path. The answers must not move.
        (
            bin(BinaryOp::LeftShift, bv("00011"), bv("001")),
            "00110",
            "11111",
        ),
        (
            bin(BinaryOp::RightShift, bv("11000"), bv("010")),
            "00110",
            "11111",
        ),
        // Widened for `>>s`, the fill is the sign bit and not a zero.
        (
            bin(BinaryOp::RightShiftSigned, bv("11000"), bv("010")),
            "11110",
            "11111",
        ),
        (
            bin(BinaryOp::RightShiftSigned, bv("01000"), bv("010")),
            "00010",
            "11111",
        ),
        // Over-wide through the same path: `<<` zeros, `>>s` saturates to a
        // word of sign bits.
        (
            bin(BinaryOp::LeftShift, bv("00011"), bv("1000")),
            "00000",
            "11111",
        ),
        (
            bin(BinaryOp::RightShiftSigned, bv("11000"), bv("1000")),
            "11111",
            "11111",
        ),
        // An x amount still poisons the whole word, widening or not.
        (
            bin(BinaryOp::LeftShift, bv("00011"), bv("x1")),
            "00000",
            "00000",
        ),
        // An unknown sign bit fills the vacated positions with unknowns, and
        // the shift carries the operand's own x up with them: `x1000 >>> 2` is
        // `xxx10`, three unknown bits from one.
        (
            bin(BinaryOp::RightShiftSigned, bv("x1000"), bv("010")),
            "00010",
            "00011",
        ),
        // `pr1522570.v`: `iir = -8` as `signed [23:0]`, `iir >>> 2` is -2.
        // 24 is the width the corpus row failed on.
        (
            bin(
                BinaryOp::RightShiftSigned,
                bv("111111111111111111111000"),
                bv("000010"),
            ),
            "111111111111111111111110",
            "111111111111111111111111",
        ),
        // reductions.
        (un(UnaryOp::ReduceAnd, bv("1x11")), "0", "0"),
        (un(UnaryOp::ReduceAnd, bv("1x01")), "0", "1"),
        (un(UnaryOp::ReduceAnd, bv("1111")), "1", "1"),
        (un(UnaryOp::ReduceOr, bv("0x00")), "0", "0"),
        (un(UnaryOp::ReduceOr, bv("0x10")), "1", "1"),
        (un(UnaryOp::ReduceXor, bv("1011")), "1", "1"),
        (un(UnaryOp::ReduceXor, bv("101x")), "0", "0"),
        // logical connectives absorb a known-false / known-true operand.
        (bin(BinaryOp::LogicAnd, bv("0000"), bv("xxxx")), "0", "1"),
        (bin(BinaryOp::LogicOr, bv("0010"), bv("xxxx")), "1", "1"),
        (bin(BinaryOp::LogicAnd, bv("0010"), bv("xxxx")), "0", "0"),
        (un(UnaryOp::LogicNot, bv("0000")), "1", "1"),
        (un(UnaryOp::LogicNot, bv("xxxx")), "0", "0"),
        // `?:`, known condition picks an arm; x condition merges them.
        (
            Expression::Conditional {
                cond: Box::new(bv("1")),
                left: Box::new(bv("1100")),
                right: Box::new(bv("1000")),
            },
            "1100",
            "1111",
        ),
        (
            Expression::Conditional {
                cond: Box::new(bv("x")),
                left: Box::new(bv("1100")),
                right: Box::new(bv("1000")),
            },
            "1000",
            "1011",
        ),
        // concat copies rails; select forwards them.
        (Expression::Concat(vec![bv("1x"), bv("01")]), "1001", "1011"),
        (
            Expression::Select {
                min: Box::new(Expression::Value(Value::Number(3))),
                max: Box::new(Expression::Value(Value::Number(2))),
                value: Box::new(bv("1x00")),
            },
            "10",
            "10",
        ),
    ];

    let mut model = String::from("MODULE main\nVAR dummy : boolean;\n");
    let c = ctx(&[]);
    let mut props = Vec::new();
    for (i, (e, want_val, want_kwn)) in cases.iter().enumerate() {
        let dr = lowered_in(e, &c);
        assert_eq!(dr.width, want_val.len(), "case {i}: width");
        let w = dr.width;
        emit!(model, "DEFINE c{i}v := {};", dr.val);
        emit!(model, "DEFINE c{i}k := {};", dr.kwn);
        props.push(format!("(c{i}v = 0ub{w}_{want_val})"));
        props.push(format!("(c{i}k = 0ub{w}_{want_kwn})"));
    }
    model.push_str(&c.shared_defines());
    emit!(model, "INVARSPEC {};", props.join(" & "));
    assert_nuxmv_holds(&model);
}

/// The seven signed heads against the LRM's own answers, evaluated by nuXmv
/// itself. Every row is a place nuXmv could have differed from Verilog and the
/// lowering would have been silently wrong: division that floors instead of
/// truncating, a remainder taking the divisor's sign, a logical `>>` where an
/// arithmetic one was meant. It is also the direct regression for the refusals
/// this replaces: `-1 >= 1` answering `255 >= 1` is the wrong verdict that was
/// refused rather than emitted.
#[test]
fn signed_operators_match_the_lrm_answers_in_nuxmv() {
    // 4-bit two's complement throughout: 1111 = -1, 1001 = -7, 1000 = -8.
    let cases: Vec<(Expression, &str, &str)> = vec![
        // 11.4.1: truncate toward zero, not floor: -7 / 2 = -3 (1101).
        (
            bin(BinaryOp::DivSigned, bv("1001"), bv("0010")),
            "1101",
            "1111",
        ),
        // 7 / -2 = -3 likewise.
        (
            bin(BinaryOp::DivSigned, bv("0111"), bv("1110")),
            "1101",
            "1111",
        ),
        // The remainder takes the dividend's sign: -7 % 2 = -1 (1111).
        (
            bin(BinaryOp::ModSigned, bv("1001"), bv("0010")),
            "1111",
            "1111",
        ),
        // ... and 7 % -2 = +1, the sign of the divisor being irrelevant.
        (
            bin(BinaryOp::ModSigned, bv("0111"), bv("1110")),
            "0001",
            "1111",
        ),
        // The one overflowing quotient: -8 / -1 has no 4-bit positive
        // answer, and wraps back to -8, as a Verilog simulator does.
        (
            bin(BinaryOp::DivSigned, bv("1000"), bv("1111")),
            "1000",
            "1111",
        ),
        (
            bin(BinaryOp::ModSigned, bv("1000"), bv("1111")),
            "0000",
            "1111",
        ),
        // Zero divisor and x-poison are the unsigned twins' rules unchanged.
        (
            bin(BinaryOp::DivSigned, bv("1001"), bv("0000")),
            "0000",
            "0000",
        ),
        (
            bin(BinaryOp::ModSigned, bv("100x"), bv("0010")),
            "0000",
            "0000",
        ),
        // 11.4.4, the relationals, on the pair that made this a wrong
        // verdict rather than a missing feature: -1 < 1 is true where the
        // unsigned reading answers 15 < 1.
        (
            bin(BinaryOp::LessThanSigned, bv("1111"), bv("0001")),
            "1",
            "1",
        ),
        (
            bin(BinaryOp::GreaterThanEqualSigned, bv("1111"), bv("0001")),
            "0",
            "1",
        ),
        (
            bin(BinaryOp::LessThanEqualSigned, bv("1000"), bv("1000")),
            "1",
            "1",
        ),
        (
            bin(BinaryOp::GreaterThanSigned, bv("0001"), bv("1111")),
            "1",
            "1",
        ),
        // An x operand poisons a signed relational exactly as an unsigned one.
        (
            bin(BinaryOp::LessThanSigned, bv("111x"), bv("0001")),
            "0",
            "0",
        ),
        // 11.4.10: `>>s` fills from the sign bit: -8 >>> 1 = -4 (1100).
        (
            bin(BinaryOp::RightShiftSigned, bv("1000"), bv("01")),
            "1100",
            "1111",
        ),
        // A positive operand shifts in zeros, as ever.
        (
            bin(BinaryOp::RightShiftSigned, bv("0110"), bv("01")),
            "0011",
            "1111",
        ),
        // Shifting a negative value by ≥ width leaves all sign bits, which
        // is where the unsigned clamp-to-zero would have answered 0000.
        (
            bin(BinaryOp::RightShiftSigned, bv("1000"), bv("1000")),
            "1111",
            "1111",
        ),
        // 11.8.4 through the shift: an unknown sign bit fills the vacated
        // positions with unknowns rather than with a known bit. `x100 >>> 1`
        // is unknown in two places: the vacated top bit and the old sign
        // bit that moved down into position 2, leaving `xx10`.
        (
            bin(BinaryOp::RightShiftSigned, bv("x100"), bv("01")),
            "0010",
            "0011",
        ),
        // An x in the shift amount still poisons the whole word (11.4.10).
        (
            bin(BinaryOp::RightShiftSigned, bv("1000"), bv("x1")),
            "0000",
            "0000",
        ),
        // Widening under a signed head sign-extends: the 2-bit -1 must
        // become the 4-bit -1 before the comparison, not the value 3.
        (
            bin(BinaryOp::LessThanSigned, bv("11"), bv("0001")),
            "1",
            "1",
        ),
        // ... and the same widening inside a division: -1 / 1 = -1.
        (
            bin(BinaryOp::DivSigned, bv("11"), bv("0001")),
            "1111",
            "1111",
        ),
        // The unsigned twins are untouched by any of this: 15 >= 1.
        (
            bin(BinaryOp::GreaterThanEqual, bv("1111"), bv("0001")),
            "1",
            "1",
        ),
        (
            bin(BinaryOp::RightShift, bv("1000"), bv("01")),
            "0100",
            "1111",
        ),
    ];

    let mut model = String::from("MODULE main\nVAR dummy : boolean;\n");
    let c = ctx(&[]);
    let mut props = Vec::new();
    for (i, (e, want_val, want_kwn)) in cases.iter().enumerate() {
        let dr = lowered_in(e, &c);
        assert_eq!(dr.width, want_val.len(), "case {i}: width");
        let w = dr.width;
        emit!(model, "DEFINE s{i}v := {};", dr.val);
        emit!(model, "DEFINE s{i}k := {};", dr.kwn);
        props.push(format!("(s{i}v = 0ub{w}_{want_val})"));
        props.push(format!("(s{i}k = 0ub{w}_{want_kwn})"));
    }
    model.push_str(&c.shared_defines());
    emit!(model, "INVARSPEC {};", props.join(" & "));
    assert_nuxmv_holds(&model);
}

/// Clause 11.4.10. `**` against the LRM's own answers, evaluated by
/// nuXmv. The rows that matter are the truncating ones: `15 ** 10` is
/// `1` in four bits and `0xac61` in sixteen, which is only true if every
/// stage truncates rather than one wide product being cut at the end,
/// the silent wrong answer this guards against, here for the exponent.
#[test]
fn power_matches_the_lrm_answers_in_nuxmv() {
    let cases: Vec<(Expression, &str, &str)> = vec![
        // 2 ** 3 = 8, in four bits.
        (bin(BinaryOp::Power, bv("0010"), bv("011")), "1000", "1111"),
        // 3 ** 3 = 27, which four bits hold as 11.
        (bin(BinaryOp::Power, bv("0011"), bv("011")), "1011", "1111"),
        // 2 ** 5 = 32: every set bit is above the fourth, so the answer is 0.
        (bin(BinaryOp::Power, bv("0010"), bv("101")), "0000", "1111"),
        // "The result value is 1 if the second operand is zero": for every
        // first operand, `0 ** 0` included.
        (bin(BinaryOp::Power, bv("0111"), bv("000")), "0001", "1111"),
        (bin(BinaryOp::Power, bv("0000"), bv("000")), "0001", "1111"),
        // 0  positive is 0; 1  anything known is 1.
        (bin(BinaryOp::Power, bv("0000"), bv("011")), "0000", "1111"),
        (bin(BinaryOp::Power, bv("0001"), bv("111")), "0001", "1111"),
        // `pr2823711.v`'s pair, and the whole reason the stages truncate:
        // 15 ** 10 is 1 at the operand's own width ...
        (
            bin(BinaryOp::Power, bv("1111"), bv("001010")),
            "0001",
            "1111",
        ),
        // ... and 0xac61 when the context widened the base to sixteen bits.
        (
            bin(BinaryOp::Power, bv("0000000000001111"), bv("001010")),
            "1010110001100001",
            "1111111111111111",
        ),
        // The result is the left operand's width whatever the exponent's
        // is (the exponent is self-determined), so a six-bit exponent over a
        // four-bit base still gives four bits.
        (
            bin(BinaryOp::Power, bv("0010"), bv("000011")),
            "1000",
            "1111",
        ),
        // Word poison, from either side: `br_gh7.v` is the first,
        // `pr2909386b.v` the second.
        (bin(BinaryOp::Power, bv("001x"), bv("011")), "0000", "0000"),
        (bin(BinaryOp::Power, bv("0010"), bv("01x")), "0000", "0000"),
    ];

    let mut model = String::from("MODULE main\nVAR dummy : boolean;\n");
    let c = ctx(&[]);
    let mut props = Vec::new();
    for (i, (e, want_val, want_kwn)) in cases.iter().enumerate() {
        let dr = lowered_in(e, &c);
        assert_eq!(dr.width, want_val.len(), "case {i}: width");
        let w = dr.width;
        emit!(model, "DEFINE q{i}v := {};", dr.val);
        emit!(model, "DEFINE q{i}k := {};", dr.kwn);
        props.push(format!("(q{i}v = 0ub{w}_{want_val})"));
        props.push(format!("(q{i}k = 0ub{w}_{want_kwn})"));
    }
    model.push_str(&c.shared_defines());
    emit!(model, "INVARSPEC {};", props.join(" & "));
    assert_nuxmv_holds(&model);
}

/// Every LRM table a `z` can reach, under [`XzMode::Split`], answered by
/// nuXmv itself.
///
/// The rows are chosen against the failure mode of the split rather than
/// against the operators most likely to be used. Distinguishing `x` from `z`
/// costs no state (the pair `(val 1, kwn 0)` was simply unreachable before),
/// so what it costs instead is the canonicality invariant, and the way to get
/// this wrong is to let a `z` bit leak out of an operator whose LRM answer
/// is `x`: `1 & z`, `0 | z`, `~z`, a reduction, an ambiguous `?:`. Each of
/// those has a row here, and each would come back `z` (kwn 0 with the value bit
/// set) if [`Lowered::x_canon`] were dropped from its head.
///
/// The `===` rows are the ones the mode exists for; the rest are the
/// obligations it incurs.
#[test]
fn xz_split_answers_the_lrm_tables_in_nuxmv() {
    // Split rails: `z` is (val 1, kwn 0), `x` is (val 0, kwn 0).
    let cases: Vec<(Expression, &str, &str)> = vec![
        // Table 11-11: the whole point. `x` and `z` participate and must
        // match, so two different unknowns compare unequal.
        (bin(BinaryOp::CaseEqual, bv("x"), bv("z")), "0", "1"),
        (bin(BinaryOp::CaseEqual, bv("z"), bv("z")), "1", "1"),
        (bin(BinaryOp::CaseEqual, bv("x"), bv("x")), "1", "1"),
        (bin(BinaryOp::CaseNotEqual, bv("x"), bv("z")), "1", "1"),
        // And per bit, which is what a `case` label with mixed unknowns is
        // (12.5.1 matches by `===`): `3'bx11` must not absorb `3'bz11`.
        (bin(BinaryOp::CaseEqual, bv("x11"), bv("z11")), "0", "1"),
        (bin(BinaryOp::CaseEqual, bv("1x0z"), bv("1x0z")), "1", "1"),
        (bin(BinaryOp::CaseEqual, bv("1x0z"), bv("1x0x")), "0", "1"),
        // Table 11-12/11-13: `z` is absorbed exactly where `x` is, and the
        // result is `x`, never `z`: `1 & z = x`, `0 | z = x`.
        (bin(BinaryOp::BitAnd, bv("1"), bv("z")), "0", "0"),
        (bin(BinaryOp::BitAnd, bv("0"), bv("z")), "0", "1"),
        (bin(BinaryOp::BitOr, bv("1"), bv("z")), "1", "1"),
        (bin(BinaryOp::BitOr, bv("0"), bv("z")), "0", "0"),
        (bin(BinaryOp::Xor, bv("1"), bv("z")), "0", "0"),
        // Table 11-15: `~z = x`.
        (un(UnaryOp::BitNot, bv("z")), "0", "0"),
        // Reductions fold the same tables, so a `z` bit is an unknown bit and
        // never a 1: `&(1z11)` is x, not 1.
        (un(UnaryOp::ReduceAnd, bv("1z11")), "0", "0"),
        (un(UnaryOp::ReduceAnd, bv("1z01")), "0", "1"),
        (un(UnaryOp::ReduceOr, bv("0z00")), "0", "0"),
        (un(UnaryOp::ReduceOr, bv("0z10")), "1", "1"),
        (un(UnaryOp::ReduceXor, bv("101z")), "0", "0"),
        // 11.4.7 truth values: a word of `z` bits is not true, and the
        // absorbing cases still absorb.
        (bin(BinaryOp::LogicAnd, bv("0000"), bv("zzzz")), "0", "1"),
        (bin(BinaryOp::LogicAnd, bv("0010"), bv("zzzz")), "0", "0"),
        (bin(BinaryOp::LogicOr, bv("0010"), bv("zzzz")), "1", "1"),
        (un(UnaryOp::LogicNot, bv("zzzz")), "0", "0"),
        // Word poison reads `z` as unknown (11.4.3's rule names both).
        (bin(BinaryOp::Add, bv("000z"), bv("0001")), "0000", "0000"),
        (bin(BinaryOp::Equal, bv("000z"), bv("0000")), "0", "0"),
        (bin(BinaryOp::LessThan, bv("000z"), bv("0010")), "0", "0"),
        // 11.4.10: the data path forwards bits, so a `z` shifts like any
        // other bit and the vacated position is a known 0.
        (
            bin(BinaryOp::RightShift, bv("1z00"), bv("01")),
            "0110",
            "1101",
        ),
        // An unknown shift amount still poisons the whole word to x.
        (
            bin(BinaryOp::LeftShift, bv("0011"), bv("z1")),
            "0000",
            "0000",
        ),
        // 11.4.11: a known condition picks its arm outright, `z` included...
        (
            Expression::Conditional {
                cond: Box::new(bv("1")),
                left: Box::new(bv("zz00")),
                right: Box::new(bv("1111")),
            },
            "1100",
            "0011",
        ),
        // ...but Table 11-20's `z` row and column are all `x`, so an ambiguous
        // condition merging two identical `z` words still gives `x`.
        (
            Expression::Conditional {
                cond: Box::new(bv("x")),
                left: Box::new(bv("zzzz")),
                right: Box::new(bv("zzzz")),
            },
            "0000",
            "0000",
        ),
        // Pure juxtaposition and selection forward the bit as it stands.
        (Expression::Concat(vec![bv("1z"), bv("01")]), "1101", "1011"),
        (
            Expression::Select {
                min: Box::new(Expression::Value(Value::Number(3))),
                max: Box::new(Expression::Value(Value::Number(2))),
                value: Box::new(bv("1z00")),
            },
            "11",
            "10",
        ),
        // A select fully out of range is x, not z.
        (
            Expression::Select {
                min: Box::new(Expression::Value(Value::Number(9))),
                max: Box::new(Expression::Value(Value::Number(9))),
                value: Box::new(bv("zzzz")),
            },
            "0",
            "0",
        ),
    ];

    let mut model = String::from("MODULE main\nVAR dummy : boolean;\n");
    let c = split_ctx(&[]);
    let mut props = Vec::new();
    for (i, (e, want_val, want_kwn)) in cases.iter().enumerate() {
        let dr = lowered_in(e, &c);
        assert_eq!(dr.width, want_val.len(), "case {i}: width");
        let w = dr.width;
        emit!(model, "DEFINE s{i}v := {};", dr.val);
        emit!(model, "DEFINE s{i}k := {};", dr.kwn);
        props.push(format!("(s{i}v = 0ub{w}_{want_val})"));
        props.push(format!("(s{i}k = 0ub{w}_{want_kwn})"));
    }
    model.push_str(&c.shared_defines());
    emit!(model, "INVARSPEC {};", props.join(" & "));
    assert_nuxmv_holds(&model);
}

/// The same operator sweep as
/// [`every_operator_class_typechecks_in_nuxmv`], under the split and over
/// free variables, where the value rail is read raw, so every operand may
/// carry a `z` and the constant test's folding cannot hide a width mistake.
///
/// The property is deliberately a tautology over `val & kwn`: it forces nuXmv
/// to type-check both rails of every case and to agree they are the same
/// width, which is all this test claims. Canonicality, the property the
/// merged twin asserts, is exactly what the split gives up.
#[test]
fn every_operator_class_typechecks_under_the_xz_split() {
    let vars: &[(&str, usize)] = &[("top.a", 4), ("top.b", 4), ("top.s", 2), ("top.c", 1)];
    let a = || Expression::Var("top.a".into());
    let b = || Expression::Var("top.b".into());
    let s = || Expression::Var("top.s".into());
    let c = || Expression::Var("top.c".into());
    let cases: Vec<Expression> = vec![
        bin(BinaryOp::Add, a(), b()),
        bin(BinaryOp::Div, a(), b()),
        bin(BinaryOp::BitAnd, a(), b()),
        bin(BinaryOp::BitOr, a(), b()),
        bin(BinaryOp::Xor, a(), b()),
        bin(BinaryOp::LogicAnd, a(), c()),
        bin(BinaryOp::LeftShift, a(), s()),
        bin(BinaryOp::RightShiftSigned, a(), s()),
        bin(BinaryOp::Equal, a(), b()),
        bin(BinaryOp::CaseEqual, a(), b()),
        bin(BinaryOp::CaseNotEqual, a(), b()),
        bin(BinaryOp::LessThanSigned, a(), b()),
        bin(BinaryOp::Power, a(), s()),
        un(UnaryOp::BitNot, a()),
        un(UnaryOp::Negate, a()),
        un(UnaryOp::ReduceAnd, a()),
        un(UnaryOp::ReduceOr, a()),
        un(UnaryOp::ReduceXor, a()),
        Expression::Concat(vec![a(), s()]),
        Expression::Conditional {
            cond: Box::new(c()),
            left: Box::new(a()),
            right: Box::new(b()),
        },
        Expression::Select {
            min: Box::new(Expression::Value(Value::Number(3))),
            max: Box::new(Expression::Value(Value::Number(1))),
            value: Box::new(a()),
        },
        bin(BinaryOp::Add, a(), bv("11000011")),
        bin(BinaryOp::BitOr, signed_bv("11"), a()),
        bin(BinaryOp::BitOr, a(), bv("zzzz")),
    ];

    let mut model = String::from("MODULE main\nVAR\n");
    for (n, w) in vars {
        emit!(model, "  {}$val : unsigned word[{w}];", mangle(n));
        emit!(model, "  {}$kwn : unsigned word[{w}];", mangle(n));
    }
    let c = split_ctx(vars);
    let mut props = Vec::new();
    for (i, e) in cases.iter().enumerate() {
        let dr = lowered_in(e, &c);
        emit!(model, "DEFINE d{i}v := {};", dr.val);
        emit!(model, "DEFINE d{i}k := {};", dr.kwn);
        props.push(format!("((d{i}v & d{i}k) = (d{i}v & d{i}k))"));
    }
    model.push_str(&c.shared_defines());
    emit!(model, "INVARSPEC {};", props.join(" & "));
    assert_nuxmv_holds(&model);
}

/// A variable leaf is read raw under the split: the mask is what
/// erases `z`, so keeping it would make the whole mode a no-op on anything but
/// literals. The merged twin is `unsigned_cast_is_the_identity` above.
#[test]
fn the_xz_split_reads_a_variable_leaf_without_the_canonicalising_mask() {
    let e = Expression::Var("top.a".into());
    let merged = emit_expr(&e, &ctx(&[("top.a", 4)])).expect("lowers");
    let split = emit_expr(&e, &split_ctx(&[("top.a", 4)])).expect("lowers");
    assert_eq!(merged.val, "(top$a$val & top$a$kwn)");
    assert_eq!(split.val, "top$a$val");
    assert_eq!(merged.kwn, split.kwn);
}

/// The default mode emits the model it always did: the A/B measurement
/// between the two spellings is only meaningful if one arm is the encoder
/// without the split. A `z` literal is the one place they may differ, and
/// this pins that they do.
#[test]
fn the_merged_default_still_folds_z_into_x() {
    let merged = lowered_in(&bv("1z0x"), &ctx(&[]));
    assert_eq!(merged.val, "0ub4_1000", "z carries value 0 under the merge");
    assert_eq!(merged.kwn, "0ub4_1010");
    let split = lowered_in(&bv("1z0x"), &split_ctx(&[]));
    assert_eq!(split.val, "0ub4_1100", "z carries value 1 under the split");
    assert_eq!(split.kwn, "0ub4_1010");
}

/// `**` over free variables: the constant test above folds the exponent's
/// bits at encode time and so never emits the dynamic-bit arm at all.
#[test]
fn power_over_free_variables_typechecks_in_nuxmv() {
    let c = ctx(&[("top.a", 4), ("top.b", 3)]);
    let e = bin(
        BinaryOp::Power,
        Expression::Var("top.a".into()),
        Expression::Var("top.b".into()),
    );
    let dr = lowered_in(&e, &c);
    assert_eq!(dr.width, 4, "the result takes the base's width");
    let mut model = String::from(
        "MODULE main\nVAR top$a$val : unsigned word[4];\nVAR top$a$kwn : unsigned word[4];\n\
             VAR top$b$val : unsigned word[3];\nVAR top$b$kwn : unsigned word[3];\n",
    );
    emit!(model, "DEFINE pv := {};", dr.val);
    emit!(model, "DEFINE pk := {};", dr.kwn);
    model.push_str(&c.shared_defines());
    // Pinned by evaluation, not by shape, over every value of the free
    // exponent: for a known base of 2, `2 ** b` is `1 << b` truncated to
    // four bits, which is 0 once b reaches 4. An x anywhere still poisons.
    emit!(
        model,
        "INVARSPEC ((top$a$val = 0ub4_0010) & (top$a$kwn = 0ub4_1111) & \
             (top$b$kwn = 0ub3_111)) -> ((pk = 0ub4_1111) & \
             (pv = (case top$b$val = 0ub3_000 : 0ub4_0001; \
             top$b$val = 0ub3_001 : 0ub4_0010; top$b$val = 0ub3_010 : 0ub4_0100; \
             top$b$val = 0ub3_011 : 0ub4_1000; TRUE : 0ub4_0000; esac)));"
    );
    emit!(
        model,
        "INVARSPEC (top$a$kwn != 0ub4_1111) -> (pk = 0ub4_0000);"
    );
    assert_nuxmv_holds(&model);
}

/// The size claim, and the reason this lowering lives in the encoder rather
/// than in `sv2vs`: square-and-multiply squares the accumulator at every
/// stage, so writing it as a tree (all the IR can spell) costs
/// 2^`width(exponent)` multiplications. Naming each stage keeps it linear.
/// A 32-bit exponent is the corpus's own case (`br_gh9.v`).
#[test]
fn power_emits_text_linear_in_the_exponents_width() {
    let c = ctx(&[("top.a", 32), ("top.b", 32)]);
    let e = bin(
        BinaryOp::Power,
        Expression::Var("top.a".into()),
        Expression::Var("top.b".into()),
    );
    let dr = lowered_in(&e, &c);
    let total = dr.val.len() + dr.kwn.len() + c.shared_defines().len();
    assert!(
        total < 20_000,
        "a 32-bit exponent must not blow the emitted text up; got {total} bytes"
    );
}

/// The signed heads over free variables, not constants: proves
/// the emitted words type-check in nuXmv (the `signed()`/`unsigned()` casts
/// are only well-typed in one direction) and that every rail stays
/// canonical, which the constant test above cannot see.
#[test]
fn signed_operator_heads_typecheck_over_free_variables_in_nuxmv() {
    let vars: &[(&str, usize)] = &[("top.a", 4), ("top.b", 4), ("top.s", 2), ("top.n", 2)];
    let a = || Expression::Var("top.a".into());
    let b = || Expression::Var("top.b".into());
    let s = || Expression::Var("top.s".into());
    let n = || Expression::Var("top.n".into());
    let cases: Vec<Expression> = vec![
        bin(BinaryOp::DivSigned, a(), b()),
        bin(BinaryOp::ModSigned, a(), b()),
        bin(BinaryOp::LessThanSigned, a(), b()),
        bin(BinaryOp::LessThanEqualSigned, a(), b()),
        bin(BinaryOp::GreaterThanSigned, a(), b()),
        bin(BinaryOp::GreaterThanEqualSigned, a(), b()),
        bin(BinaryOp::RightShiftSigned, a(), s()),
        // mixed widths, so the sign-extending widening is exercised on a
        // non-constant: the `extend(signed(...))` path
        bin(BinaryOp::DivSigned, a(), n()),
        bin(BinaryOp::LessThanSigned, n(), a()),
        // a signed literal against a variable
        bin(BinaryOp::GreaterThanSigned, signed_bv("11"), a()),
    ];

    let mut model = String::from("MODULE main\nVAR\n");
    for (name, w) in vars {
        emit!(model, "  {}$val : unsigned word[{w}];", mangle(name));
        emit!(model, "  {}$kwn : unsigned word[{w}];", mangle(name));
    }
    let c = ctx(vars);
    let mut props = Vec::new();
    for (i, e) in cases.iter().enumerate() {
        let dr = lowered_in(e, &c);
        emit!(model, "DEFINE t{i}v := {};", dr.val);
        emit!(model, "DEFINE t{i}k := {};", dr.kwn);
        props.push(format!("((t{i}v & t{i}k) = t{i}v)"));
    }
    model.push_str(&c.shared_defines());
    emit!(model, "INVARSPEC {};", props.join(" & "));
    assert_nuxmv_holds(&model);
}

/// A select whose position is only known at run time, checked
/// against 11.5.1 at every value a 5-bit position can take over a
/// 4-bit word: in range, partly past the top, partly below zero (the
/// position read as two's complement), completely outside either end, and
/// unknown. nuXmv proves the equality for all of them at once, over free
/// `a` and free `i`, which is why this is one property and not 32 cases.
#[test]
fn dynamic_select_matches_11_5_1_at_every_position_in_nuxmv() {
    const N: usize = 4; // width of the selected-from word
    const W: usize = 2; // width of the window
    const P: usize = 5; // width of the position
    let i = || Expression::Var("top.i".into());
    let e = Expression::Select {
        min: Box::new(i()),
        max: Box::new(bin(BinaryOp::Add, i(), Expression::from(W - 1))),
        value: Box::new(Expression::Var("top.a".into())),
    };
    let c = ctx(&[("top.a", N), ("top.i", P)]);
    let dr = lowered_in(&e, &c);
    assert_eq!(dr.width, W, "the window's width is the select's width");

    let mut model = String::from("MODULE main\nVAR\n");
    for (n, w) in [("top.a", N), ("top.i", P)] {
        emit!(model, "  {}$val : unsigned word[{w}];", mangle(n));
        emit!(model, "  {}$kwn : unsigned word[{w}];", mangle(n));
    }
    // Rails are canonical everywhere the encoder builds them (an x bit
    // carries value 0), and the expected words below read `a$val` as the
    // lowering does, so say so rather than quantify over states no
    // encoded design can be in.
    for (n, _) in [("top.a", N), ("top.i", P)] {
        let m = mangle(n);
        emit!(model, "INVAR ({m}$val & {m}$kwn) = {m}$val;");
    }
    emit!(model, "DEFINE dv := {};", dr.val);
    emit!(model, "DEFINE dk := {};", dr.kwn);
    model.push_str(&c.shared_defines());

    // One bit of the expected answer: the source bit when the position is
    // inside the word, an x bit (value 0, known 0) when it is not.
    let want = |rail: &str, p: i64| match p {
        p if (0..N as i64).contains(&p) => format!("top$a${rail}[{p}:{p}]"),
        _ => "0ub1_0".to_string(),
    };
    let mut props = Vec::new();
    for idx in 0..(1u64 << P) {
        // The position is two's complement at its own width: the producer
        // widened it so that a correction like `i - lower` cannot wrap.
        let lo = if idx >= 1 << (P - 1) {
            idx as i64 - (1 << P)
        } else {
            idx as i64
        };
        let word = |rail: &str| {
            (0..W)
                .rev()
                .map(|j| want(rail, lo + j as i64))
                .collect::<Vec<_>>()
                .join(" :: ")
        };
        props.push(format!(
            "(((top$i$kwn = {ones}) & (top$i$val = {val})) -> \
                 ((dv = ({v})) & (dk = ({k}))))",
            ones = ones(P),
            val = const_word(P, idx as usize),
            v = word("val"),
            k = word("kwn"),
        ));
    }
    // An x anywhere in the position makes the whole read x (11.5.1).
    props.push(format!(
        "((top$i$kwn != {}) -> ((dv = {z}) & (dk = {z})))",
        ones(P),
        z = zeros(W),
    ));
    emit!(model, "INVARSPEC {};", props.join(" &\n  "));
    assert_nuxmv_holds(&model);
}

/// The write half of a run-time part-select, at the same five positions: a
/// window completely outside the word (or at an x position) leaves the data
/// alone, and one partly outside writes only the bits in range (11.5.1).
#[test]
fn dynamic_part_select_write_affects_only_the_in_range_bits_in_nuxmv() {
    if !crate::nuxmv::nuxmv_available() {
        eprintln!("skipping: nuXmv not on PATH");
        return;
    }
    // `y` starts all zero, then `y[i +: w] = all ones` writes through a
    // run-time position; the assertion names the word that leaves. `w = 1`
    // is the unpadded branch of the splice, so it gets its own rows.
    let case = |bounds: &str, rhs: &str, index: &str, want: &str| {
        format!(
            "( block 0 ( initial ( ls \
                 ( := top.y 4'b0000 ) ( := top.i {index} ) \
                 ( := ( select {bounds} top.y ) {rhs} ) \
                 ( assert ( === top.y {want} ) ) ) ) ) \
                 ( declared top.y[4] top.i[5] )"
        )
    };
    let pair = ("top.i ( + top.i 1'b1 )", "2'b11");
    let bit = ("top.i top.i", "1'b1");
    for (shape, index, want, why) in [
        (pair, "5'b00001", "4'b0110", "two bits, wholly inside"),
        (
            pair,
            "5'b00011",
            "4'b1000",
            "top bit in, position 4 dropped",
        ),
        (
            pair,
            "5'b11111",
            "4'b0001",
            "position -1 dropped, position 0 written",
        ),
        (pair, "5'b00100", "4'b0000", "wholly above the word"),
        (pair, "5'b11110", "4'b0000", "wholly below the word"),
        (pair, "5'bxxxxx", "4'b0000", "unknown position"),
        (bit, "5'b00010", "4'b0100", "one bit, inside"),
        (bit, "5'b00100", "4'b0000", "one bit, above the word"),
        (bit, "5'b11111", "4'b0000", "one bit, below the word"),
        (bit, "5'bxxxxx", "4'b0000", "one bit, unknown position"),
    ] {
        let (bounds, rhs) = shape;
        let model = encode(&parse(&case(bounds, rhs, index, want))).expect("encodable");
        match crate::nuxmv::run_bmc(&model, 12) {
            Ok(crate::nuxmv::Verdict::Holds { .. }) => {}
            other => panic!("{why} ({index} ⇒ {want}) failed: {other:?}\n{model}"),
        }
    }
}

/// The shape `sv2vs` emits for a sign-extending width conversion
/// (1800-2023 11.8.2/11.8.3), pinned against nuXmv rather than against
/// this file. The fill is `W-w` copies of the operand's top bit, the IR
/// having no replication head: `concat` forwards each bit as it stands, so
/// the fill is right for `0`, `1`, `x` and `z` alike. The shorter spelling,
/// that bit negated at the fill's width, since -1 is all ones and -0 is 0,
/// names the operand twice whatever the widths but cannot carry a `z`
/// (11.4.3 poisons the whole word); the third case below is the answer both
/// spellings share, an unknown top bit giving 11.8.4's unknown fill.
#[test]
fn sign_extension_idiom_fills_from_the_top_bit_in_nuxmv() {
    // ( concat ( select msb msb op ) ... <fill copies> ... op )
    fn sign_extend(bits: &str, to: usize) -> Expression {
        let from = bits.len();
        let msb = || Expression::Value(Value::Number(from - 1));
        let top = || Expression::Select {
            min: Box::new(msb()),
            max: Box::new(msb()),
            value: Box::new(bv(bits)),
        };
        let mut parts: Vec<Expression> = (0..to - from).map(|_| top()).collect();
        parts.push(bv(bits));
        Expression::Concat(parts)
    }

    let cases: Vec<(Expression, &str, &str)> = vec![
        (sign_extend("1010", 8), "11111010", "11111111"),
        (sign_extend("0101", 8), "00000101", "11111111"),
        // 11.8.4: an unknown top bit bit-fills the extension with unknowns
        // and leaves the operand's own bits alone.
        (sign_extend("x101", 8), "00000101", "00000111"),
        (sign_extend("1010", 5), "11010", "11111"),
        (sign_extend("x010", 5), "00010", "00111"),
    ];

    let mut model = String::from("MODULE main\nVAR dummy : boolean;\n");
    let c = ctx(&[]);
    let mut props = Vec::new();
    for (i, (e, want_val, want_kwn)) in cases.iter().enumerate() {
        let dr = lowered_in(e, &c);
        assert_eq!(dr.width, want_val.len(), "case {i}: width");
        let w = dr.width;
        emit!(model, "DEFINE s{i}v := {};", dr.val);
        emit!(model, "DEFINE s{i}k := {};", dr.kwn);
        props.push(format!("(s{i}v = 0ub{w}_{want_val})"));
        props.push(format!("(s{i}k = 0ub{w}_{want_kwn})"));
    }
    model.push_str(&c.shared_defines());
    emit!(model, "INVARSPEC {};", props.join(" & "));
    assert_nuxmv_holds(&model);
}

#[test]
fn a_variable_shift_amount_typechecks_under_an_assign() {
    // nuXmv bounds a shift by the amount's *declared* width, not its reachable
    // value: `a >> b` with `a : word[w]`, `b : word[k]` needs `2^k - 1 <= w`.
    // The clamp in `lower_shift` pins the amount to `0..w-1` but cannot make
    // `k` smaller, so a `w` strictly between a power of two and the next one
    // minus one (5, 24, ...) has to shift in a wider datum and truncate back.
    //
    // The check fires only once the model has an `ASSIGN` section — every
    // other nuXmv test here is `VAR` + `DEFINE` + `INVARSPEC` and runs blind
    // to it, which is why `pr1522570.v` reached the corpus as a SOLVER-FAIL.
    let vars: &[(&str, usize)] = &[
        ("top.a5", 5),
        ("top.a24", 24),
        ("top.a32", 32),
        ("top.s", 6),
    ];
    let s = || Expression::Var("top.s".into());
    let mut cases = Vec::new();
    for datum in ["top.a5", "top.a24", "top.a32"] {
        for op in [
            BinaryOp::LeftShift,
            BinaryOp::RightShift,
            BinaryOp::RightShiftSigned,
        ] {
            cases.push(bin(op, Expression::Var(datum.into()), s()));
        }
    }

    let mut model = String::from("MODULE main\nVAR\n");
    for (n, w) in vars {
        emit!(model, "  {}$val : unsigned word[{w}];", mangle(n));
        emit!(model, "  {}$kwn : unsigned word[{w}];", mangle(n));
    }
    let c = ctx(vars);
    let mut defs = String::new();
    let mut assigns = String::from("ASSIGN\n");
    let mut props = Vec::new();
    for (i, e) in cases.iter().enumerate() {
        let dr = lowered_in(e, &c);
        emit!(model, "  o{i} : unsigned word[{}];", dr.width);
        emit!(defs, "DEFINE d{i}v := {};", dr.val);
        emit!(defs, "DEFINE d{i}k := {};", dr.kwn);
        // The shift has to reach a `next()` for nuXmv to range-check it.
        emit!(assigns, "  next(o{i}) := d{i}v;");
        props.push(format!("((d{i}v & d{i}k) = d{i}v)"));
    }
    model.push_str(&defs);
    model.push_str(&c.shared_defines());
    model.push_str(&assigns);
    emit!(model, "INVARSPEC {};", props.join(" & "));
    assert_nuxmv_holds(&model);
}
