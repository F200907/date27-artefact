//! Dual-rail expression lowering, at the text level: what `emit_expr` builds
//! for each operator class, each width rule and each x/z rule. Spec for
//! `rails.rs` and `lower.rs`, i.e. all of `EXT(words)`.
//!
//! The tests that hand a model to nuXmv and check the *answer* against the LRM
//! are `expr_nuxmv.rs`; these assert the shape of the text.

use super::*;

#[test]
fn example_simple_lowers_known_literal() {
    // Constants are emitted in nuXmv binary word syntax (`0ub<w>_<bits>`).
    let dr = lowered(&Expression::from(1usize), &[]);
    assert_eq!(dr.val, "0ub1_1", "value word of 1'b1");
    assert_eq!(dr.kwn, "0ub1_1", "1'b1 is fully known");
    assert_eq!(dr.width, 1);
}

#[test]
fn example_intermediate_lowers_bitwise_and() {
    let e = Expression::Binary {
        op: BinaryOp::BitAnd,
        left: Box::new(Expression::Var("top.a".into())),
        right: Box::new(Expression::Var("top.b".into())),
    };
    let dr = lowered(&e, &[("top.a", 4), ("top.b", 4)]);
    assert!(dr.val.contains("top$a$val") && dr.val.contains("top$b$val"));
    // Known rail must reference both operands' known masks (X-rule).
    assert!(dr.kwn.contains("top$a$kwn") && dr.kwn.contains("top$b$kwn"));
    assert_eq!(dr.width, 4);
}

#[test]
fn literal_with_x_bit_clears_that_known_bit() {
    // z folds into x; the canonical value rail puts 0 under every unknown bit.
    let dr = lowered(&bv("1x0z"), &[]);
    assert_eq!(dr.val, "0ub4_1000");
    assert_eq!(dr.kwn, "0ub4_1010");
    assert_eq!(dr.width, 4);
}

#[test]
fn bare_number_is_a_known_int_width_constant() {
    // Unsized IR number (delay amount, select bound): 32 bits, known.
    let dr = lowered(&Expression::Value(Value::Number(3)), &[]);
    assert_eq!(dr.width, INT_WIDTH);
    assert_eq!(dr.kwn, ones(INT_WIDTH));
    assert!(dr.val.ends_with("11"), "value rail was {}", dr.val);
}

#[test]
fn variable_read_masks_value_with_its_known_rail() {
    // Canonicalisation happens at the leaf, so `===` can compare both rails
    // and `emit_trans` need not constrain the state words.
    let dr = lowered(&Expression::Var("top.a".into()), &[("top.a", 4)]);
    assert_eq!(dr.val, "(top$a$val & top$a$kwn)");
    assert_eq!(dr.kwn, "top$a$kwn");
    assert_eq!(dr.width, 4);
}

#[test]
fn prev_and_next_views_read_the_other_state_copies() {
    let d = {
        let mut d = Design::new();
        d.declared.push(Variable::Sized {
            name: "top.a".into(),
            size: 2,
        });
        d
    };
    let e = Expression::Var("top.a".into());
    let prev = emit_expr(&e, &ExprCtx::new(&d).with_view(RailView::Prev)).unwrap();
    assert_eq!(prev.kwn, "top$a$prev_kwn");
    let next = emit_expr(&e, &ExprCtx::new(&d).with_view(RailView::Next)).unwrap();
    assert_eq!(next.kwn, "next(top$a$kwn)");
}

#[test]
fn staged_view_reads_the_run_local_namespace() {
    // `Staged { proc, at }` has no state var of its own; with no
    // reaching-definition environment it names the position's own slot,
    // `p{proc}$q{at}$...`.
    let d = {
        let mut d = Design::new();
        d.declared.push(Variable::Sized {
            name: "top.foo".into(),
            size: 2,
        });
        d
    };
    let e = Expression::Var("top.foo".into());
    let staged = emit_expr(
        &e,
        &ExprCtx::new(&d).with_view(RailView::Staged { proc: 1, at: 2 }),
    )
    .unwrap();
    assert_eq!(staged.val, "(p1$q2$top$foo$val & p1$q2$top$foo$kwn)");
    assert_eq!(staged.kwn, "p1$q2$top$foo$kwn");
}

#[test]
fn unknown_variable_is_an_error_not_a_guess() {
    assert_eq!(
        emit_expr(&Expression::Var("top.nope".into()), &ctx(&[])),
        Err(ExprError::UnknownVariable("top.nope".into()))
    );
}

#[test]
fn unsigned_literal_zero_extends_when_widened() {
    // `&` widens both operands to max(lw, rw); unsigned means zero-fill.
    let e = bin(BinaryOp::BitAnd, bv("11"), bv("1111"));
    let dr = lowered(&e, &[]);
    assert_eq!(dr.width, 4);
    assert!(dr.val.contains("0ub4_0011"), "got {}", dr.val);
}

#[test]
fn signed_literal_sign_extends_when_widened() {
    // The literal `signed` flag is honoured, and only there.
    let e = bin(BinaryOp::BitAnd, signed_bv("11"), bv("1111"));
    let dr = lowered(&e, &[]);
    assert!(dr.val.contains("0ub4_1111"), "got {}", dr.val);
}

#[test]
fn widening_a_non_constant_extends_the_known_mask_with_ones() {
    // The bits added by a zero-extension are known zeros, so `kwn` gains
    // ONES, not zeros: the one place the two rails extend differently.
    let e = bin(
        BinaryOp::BitAnd,
        Expression::Var("top.a".into()),
        Expression::Var("top.b".into()),
    );
    let dr = lowered(&e, &[("top.a", 2), ("top.b", 4)]);
    assert_eq!(dr.width, 4);
    assert!(dr.val.contains("0ub2_00 :: (top$a$val"), "got {}", dr.val);
    assert!(dr.kwn.contains("0ub2_11 :: top$a$kwn"), "got {}", dr.kwn);
}

// emit_expr: per-operator X-rules

#[test]
fn bitwise_and_known_mask_has_both_absorbing_terms() {
    let e = bin(
        BinaryOp::BitAnd,
        Expression::Var("top.a".into()),
        Expression::Var("top.b".into()),
    );
    let dr = lowered(&e, &[("top.a", 4), ("top.b", 4)]);
    // known iff both known, OR either operand is a known 0.
    assert!(dr.kwn.contains("(top$a$kwn & (!(top$a$val & top$a$kwn)))"));
    assert!(dr.kwn.contains("(top$b$kwn & (!(top$b$val & top$b$kwn)))"));
}

#[test]
fn bitwise_or_known_mask_absorbs_known_ones() {
    let e = bin(
        BinaryOp::BitOr,
        Expression::Var("top.a".into()),
        Expression::Var("top.b".into()),
    );
    let dr = lowered(&e, &[("top.a", 4), ("top.b", 4)]);
    assert!(dr.kwn.contains("(top$a$kwn & (top$a$val & top$a$kwn))"));
    assert!(dr.val.starts_with("((top$a$val & top$a$kwn) | "));
}

#[test]
fn bitwise_xor_has_no_absorbing_case() {
    let e = bin(
        BinaryOp::Xor,
        Expression::Var("top.a".into()),
        Expression::Var("top.b".into()),
    );
    let dr = lowered(&e, &[("top.a", 4), ("top.b", 4)]);
    assert_eq!(dr.kwn, "(top$a$kwn & top$b$kwn)");
}

#[test]
fn bitnot_passes_the_known_mask_through_unchanged() {
    let dr = lowered(
        &un(UnaryOp::BitNot, Expression::Var("top.a".into())),
        &[("top.a", 4)],
    );
    assert_eq!(dr.kwn, "top$a$kwn");
}

#[test]
fn arithmetic_poisons_the_whole_word_not_single_bits() {
    // The known rail is an all-or-nothing `case`, never a per-bit mask
    // combination of the operand masks.
    let e = bin(
        BinaryOp::Add,
        Expression::Var("top.a".into()),
        Expression::Var("top.b".into()),
    );
    let dr = lowered(&e, &[("top.a", 4), ("top.b", 4)]);
    assert_eq!(
        dr.kwn,
        "(case ((top$a$kwn = 0ub4_1111) & (top$b$kwn = 0ub4_1111)) : 0ub4_1111; TRUE : 0ub4_0000; esac)"
    );
    assert!(dr.val.contains(" + "));
    assert_eq!(dr.width, 4);
}

#[test]
fn division_also_poisons_on_a_zero_divisor() {
    let e = bin(
        BinaryOp::Div,
        Expression::Var("top.a".into()),
        Expression::Var("top.b".into()),
    );
    let dr = lowered(&e, &[("top.a", 4), ("top.b", 4)]);
    // The zero-divisor guard is in the same condition that gates the SMV
    // division, so nuXmv never evaluates `x / 0`.
    assert!(dr.val.contains("!= 0ub4_0000"), "got {}", dr.val);
    assert!(dr.kwn.contains("!= 0ub4_0000"), "got {}", dr.kwn);
}

/// Under [`DivisorEncoding::Opaque`] the divisor is a hoisted `VAR`, and
/// the bit trick is gone: a `VAR` is the only leaf nuXmv cannot fold.
#[test]
fn an_opaque_divisor_is_a_var_pinned_by_an_invar() {
    let e = bin(
        BinaryOp::Div,
        Expression::Var("top.a".into()),
        Expression::Var("top.b".into()),
    );
    let c = ctx(&[("top.a", 4), ("top.b", 4)]).with_divisors(DivisorEncoding::Opaque);
    let dr = lowered_in(&e, &c);
    assert!(dr.val.contains(" / _nz$0"), "got {}", dr.val);
    assert!(
        !dr.val.contains(" | ((!("),
        "the bit trick must not survive: {}",
        dr.val
    );
    let section = c.opaque_divisors();
    assert!(
        section.contains("_nz$0 : unsigned word[4];"),
        "got {section}"
    );
    assert!(
        section.contains("INVAR\n  _nz$0 = (case ((top$b$val & top$b$kwn) != 0ub4_0000)"),
        "got {section}"
    );
    // The zero stand-in, never observed: `good` already selects all-x there.
    assert!(section.contains("TRUE : 0ub4_0001"), "got {section}");
}

/// One divisor costs one `VAR` however often the design divides by it,
/// the whole reason the fallback is affordable at all (`pr2673846.v` has
/// 265 division sites over 12 distinct divisors).
#[test]
fn identical_opaque_divisors_share_one_var() {
    let c = ctx(&[("top.a", 4), ("top.b", 4)]).with_divisors(DivisorEncoding::Opaque);
    for op in [BinaryOp::Div, BinaryOp::Mod] {
        let e = bin(
            op,
            Expression::Var("top.a".into()),
            Expression::Var("top.b".into()),
        );
        let dr = lowered_in(&e, &c);
        assert!(dr.val.contains("_nz$0"), "got {}", dr.val);
    }
    assert_eq!(
        var_declarations(&c.opaque_divisors(), "_nz$0").len(),
        1,
        "one VAR for one divisor, got:\n{}",
        c.opaque_divisors()
    );
    assert!(
        !c.opaque_divisors().contains("_nz$1"),
        "a second VAR was bound:\n{}",
        c.opaque_divisors()
    );
}

/// The default is unchanged, so no design that builds today pays for the
/// fallback channel.
#[test]
fn the_default_encoding_hoists_no_divisor_var() {
    let e = bin(
        BinaryOp::Div,
        Expression::Var("top.a".into()),
        Expression::Var("top.b".into()),
    );
    let c = ctx(&[("top.a", 4), ("top.b", 4)]);
    let dr = lowered_in(&e, &c);
    assert!(dr.val.contains(" | ((!("), "got {}", dr.val);
    assert_eq!(c.opaque_divisors(), "");
}

#[test]
fn modulo_lowers_to_the_smv_mod_keyword() {
    let e = bin(BinaryOp::Mod, bv("0101"), bv("0011"));
    let dr = lowered(&e, &[]);
    assert!(dr.val.contains(" mod "), "got {}", dr.val);
}

#[test]
fn relational_is_one_bit_and_unknown_under_any_x() {
    let e = bin(
        BinaryOp::LessThan,
        Expression::Var("top.a".into()),
        Expression::Var("top.b".into()),
    );
    let dr = lowered(&e, &[("top.a", 4), ("top.b", 4)]);
    assert_eq!(dr.width, 1);
    assert_eq!(
        dr.kwn,
        "word1(((top$a$kwn = 0ub4_1111) & (top$b$kwn = 0ub4_1111)))"
    );
}

#[test]
fn logical_equality_is_word_poisoned() {
    let dr = lowered(&bin(BinaryOp::Equal, bv("1x"), bv("11")), &[]);
    assert_eq!(dr.width, 1);
    assert!(dr.kwn.starts_with("word1("));
}

#[test]
fn case_equality_is_always_known_and_reads_both_rails() {
    let dr = lowered(&bin(BinaryOp::CaseEqual, bv("1x"), bv("1x")), &[]);
    assert_eq!(dr.kwn, "0ub1_1", "=== never yields x");
    // Both rails take part in the comparison.
    assert!(dr.val.contains("0ub2_10 = 0ub2_10"), "got {}", dr.val);
    assert!(dr.val.contains("0ub2_10 = 0ub2_10"));
}

#[test]
fn case_inequality_is_the_negation_and_still_known() {
    let dr = lowered(&bin(BinaryOp::CaseNotEqual, bv("1x"), bv("1x")), &[]);
    assert_eq!(dr.kwn, "0ub1_1");
    assert!(dr.val.starts_with("word1((!"), "got {}", dr.val);
}

#[test]
fn logical_and_known_rail_has_both_absorbing_disjuncts() {
    let e = bin(
        BinaryOp::LogicAnd,
        Expression::Var("top.a".into()),
        Expression::Var("top.b".into()),
    );
    let dr = lowered(&e, &[("top.a", 4), ("top.b", 1)]);
    assert_eq!(dr.width, 1);
    // Known-false on either side makes the result a known 0.
    assert!(dr.kwn.contains("top$a$kwn = 0ub4_1111"));
    assert!(dr.kwn.contains("top$b$kwn = 0ub1_1"));
}

#[test]
fn reduce_and_absorbs_a_known_zero() {
    let dr = lowered(
        &un(UnaryOp::ReduceAnd, Expression::Var("top.a".into())),
        &[("top.a", 4)],
    );
    assert_eq!(dr.width, 1);
    assert!(
        dr.kwn.contains("!= 0ub4_0000"),
        "expected a known-zero test, got {}",
        dr.kwn
    );
}

#[test]
fn reduce_xor_builds_a_parity_chain_over_the_bits() {
    let dr = lowered(&un(UnaryOp::ReduceXor, bv("1011")), &[]);
    assert_eq!(dr.width, 1);
    assert_eq!(dr.val.matches(" xor ").count(), 3, "4 bits ⇒ 3 xors");
    assert_eq!(dr.kwn, "word1((0ub4_1111 = 0ub4_1111))");
}

#[test]
fn shift_keeps_the_left_width_and_poisons_on_an_unknown_amount() {
    let e = bin(
        BinaryOp::LeftShift,
        Expression::Var("top.a".into()),
        Expression::Var("top.s".into()),
    );
    let dr = lowered(&e, &[("top.a", 4), ("top.s", 2)]);
    assert_eq!(dr.width, 4, "shifts keep the left operand's width");
    assert!(
        dr.kwn.starts_with("(case (top$s$kwn = 0ub2_11)"),
        "amount must gate the whole result, got {}",
        dr.kwn
    );
    // The unknown mask is what shifts, so vacated bits come out known.
    assert!(dr.kwn.contains("(!((!top$a$kwn) << "), "got {}", dr.kwn);
}

#[test]
fn conditional_with_x_condition_merges_the_arms() {
    let e = Expression::Conditional {
        cond: Box::new(bv("x")),
        left: Box::new(Expression::Var("top.a".into())),
        right: Box::new(Expression::Var("top.b".into())),
    };
    let dr = lowered(&e, &[("top.a", 4), ("top.b", 4)]);
    // Merge arm: known only where both arms are known AND agree.
    assert!(
        dr.kwn.contains("(top$a$kwn & top$b$kwn & (!("),
        "got {}",
        dr.kwn
    );
    assert_eq!(dr.width, 4);
}

/// The emitted text must be proportional to the expression, not
/// exponential in its nesting depth: a lowering that names an operand
/// twice doubles the model per level, so a depth-24 chain needs more
/// memory than any machine has. Assert on size, not on wall time.
///
/// `?` duplicates its arms in both rails; `&` and `|` duplicate their
/// operands' known masks in the absorbing clauses. Every other operator
/// names each operand once per rail and was never exponential: the two
/// here are the measured ones, and the rule that fixes them is general.
#[test]
fn nested_operator_text_is_not_exponential() {
    let cases = [
        ("?", nested_conditional_ir(24)),
        ("&", nested_binary_ir("&", 24)),
        ("|", nested_binary_ir("|", 24)),
    ];
    for (op, ir) in cases {
        let smv = encode(&parse(&ir)).expect("encodable");
        assert!(
            smv.len() < 200_000,
            "depth-24 `{op}` chain emitted {} bytes of SMV",
            smv.len()
        );
    }
}

/// Every `_share$n` an emitted module mentions must be defined in it: the
/// pool is drained once, after everything that lowers an expression, and
/// a name whose binding was lost would be an undeclared identifier:
/// nuXmv's error, not a wrong answer, but still a broken model.
#[test]
fn every_shared_operand_a_module_names_is_defined_in_it() {
    let smv = encode(&parse(&nested_conditional_ir(24))).expect("encodable");
    /// Every `_share$<digits>` occurrence in one piece of text.
    fn mentions(text: &str, out: &mut BTreeSet<String>) {
        let mut rest = text;
        while let Some(at) = rest.find("_share$") {
            rest = &rest[at..];
            let end = rest[7..]
                .find(|c: char| !c.is_ascii_digit())
                .map_or(rest.len(), |n| n + 7);
            out.insert(rest[..end].to_string());
            rest = &rest[end..];
        }
    }
    let (mut defined, mut used) = (BTreeSet::new(), BTreeSet::new());
    for line in smv.lines() {
        match line.trim_start().strip_prefix("_share$") {
            // A binding: its own name on the left, its body on the right.
            Some(_) => {
                let (lhs, rhs) = line.split_once(":=").expect("a binding is an equation");
                mentions(lhs, &mut defined);
                mentions(rhs, &mut used);
            }
            None => mentions(line, &mut used),
        }
    }
    assert!(!defined.is_empty(), "the chain should bind operands at all");
    assert!(
        used.is_subset(&defined),
        "undefined shared operands: {:?}",
        used.difference(&defined).collect::<Vec<_>>()
    );
}

/// The same claim as a growth rate, so the test still bites if the
/// constant above is ever loosened: twelve more levels may add a bounded
/// amount of text per level, never a factor per level.
#[test]
fn nested_conditional_text_grows_linearly() {
    let short = encode(&parse(&nested_conditional_ir(12))).expect("encodable");
    let long = encode(&parse(&nested_conditional_ir(24))).expect("encodable");
    let per_level = (long.len() - short.len()) / 12;
    assert!(
        per_level < 1_000,
        "{per_level} bytes per nesting level ({} -> {})",
        short.len(),
        long.len()
    );
}

#[test]
fn concat_sums_widths_and_introduces_no_x() {
    let e = Expression::Concat(vec![bv("10"), Expression::Var("top.a".into())]);
    let dr = lowered(&e, &[("top.a", 4)]);
    assert_eq!(dr.width, 6);
    assert_eq!(dr.kwn, "(0ub2_11 :: top$a$kwn)");
}

#[test]
fn a_zero_width_operand_drops_out_of_a_concatenation() {
    // 11.4.12.1: a zero replication has no bits and is ignored wherever some
    // other operand has bits. sv2vs spells it `( concat )`, so `{{0{1'b1}},
    // 2'b11}` arrives as `( concat ( concat ) 2'b11 )` and is 2 bits wide.
    let e = Expression::Concat(vec![Expression::Concat(vec![]), bv("11")]);
    let dr = lowered(&e, &[]);
    assert_eq!(dr.width, 2);
    assert_eq!(dr.val, "(0ub2_11)");
    assert_eq!(dr.kwn, "(0ub2_11)");

    // Nesting does not resurrect the bits: an operand whose own operands are
    // all zero-width is itself zero-width.
    let e = Expression::Concat(vec![
        Expression::Concat(vec![Expression::Concat(vec![]), Expression::Concat(vec![])]),
        Expression::Var("top.a".into()),
    ]);
    let dr = lowered(&e, &[("top.a", 4)]);
    assert_eq!(dr.width, 4);
    assert_eq!(dr.val, "((top$a$val & top$a$kwn))");
}

#[test]
fn a_wholly_zero_width_concat_is_rejected() {
    // The other half of 11.4.12.1: with no operand of nonzero size the
    // concatenation has no value at all. `{0{1'b1}}` on its own, and a nest
    // of the same.
    for e in [
        Expression::Concat(vec![]),
        Expression::Concat(vec![Expression::Concat(vec![]), Expression::Concat(vec![])]),
    ] {
        assert!(matches!(
            emit_expr(&e, &ctx(&[])),
            Err(ExprError::Unsupported(_))
        ));
    }
}

#[test]
fn static_select_extracts_the_bit_range() {
    // `( select 3 2 top.a )`: bounds in source order, width = hi-lo+1.
    let e = Expression::Select {
        min: Box::new(Expression::Value(Value::Number(3))),
        max: Box::new(Expression::Value(Value::Number(2))),
        value: Box::new(Expression::Var("top.a".into())),
    };
    let dr = lowered(&e, &[("top.a", 4)]);
    assert_eq!(dr.width, 2);
    assert_eq!(dr.val, "(top$a$val & top$a$kwn)[3:2]");
    assert_eq!(dr.kwn, "(top$a$kwn)[3:2]");
}

#[test]
fn ascending_select_bounds_are_normalised() {
    // `x[0:3]` is written low-first; min/max recover the range either way.
    let e = Expression::Select {
        min: Box::new(Expression::Value(Value::Number(0))),
        max: Box::new(Expression::Value(Value::Number(3))),
        value: Box::new(Expression::Var("top.a".into())),
    };
    let dr = lowered(&e, &[("top.a", 4)]);
    assert_eq!(dr.val, "(top$a$val & top$a$kwn)[3:0]");
}

#[test]
fn fully_out_of_range_select_is_all_x() {
    let e = Expression::Select {
        min: Box::new(Expression::Value(Value::Number(9))),
        max: Box::new(Expression::Value(Value::Number(8))),
        value: Box::new(Expression::Var("top.a".into())),
    };
    let dr = lowered(&e, &[("top.a", 4)]);
    assert_eq!(dr.kwn, "0ub2_00");
}

/// 11.5.1: a partly out-of-range read returns x for the bits that are out
/// and the word's own bits for the rest. `[5:2]` of a 4-bit word is two x
/// bits over `a[3:2]`, the same answer a run-time position at 2 gives,
/// which is why this is spliced rather than refused.
#[test]
fn partially_out_of_range_select_reads_x_for_the_missing_bits() {
    let e = Expression::Select {
        min: Box::new(Expression::Value(Value::Number(5))),
        max: Box::new(Expression::Value(Value::Number(2))),
        value: Box::new(Expression::Var("top.a".into())),
    };
    let dr = lowered(&e, &[("top.a", 4)]);
    assert_eq!(dr.width, 4);
    assert!(
        dr.kwn.starts_with("(0ub2_00 :: "),
        "two x bits on top: {dr:?}"
    );
    assert!(dr.val.contains("[3:2]"), "over a[3:2]: {dr:?}");
}

/// A bit-select at a run-time position: the one bound twice, so the span
/// is 1 and no arithmetic is needed to see it.
#[test]
fn dynamic_bit_select_lowers_to_a_one_bit_window() {
    let e = Expression::Select {
        min: Box::new(Expression::Var("top.i".into())),
        max: Box::new(Expression::Var("top.i".into())),
        value: Box::new(Expression::Var("top.a".into())),
    };
    let dr = lowered(&e, &[("top.a", 4), ("top.i", 4)]);
    assert_eq!(dr.width, 1);
    assert!(dr.val.contains("top$i$val"), "the position is read: {dr:?}");
}

/// The producer contract: a position narrow enough that a wrapped
/// correction could land on a valid bit is refused, not read. Four bits
/// is the least that can hold a position into a 4-bit word and still
/// tell a negative one from a large positive one.
#[test]
fn a_dynamic_bound_too_narrow_to_go_out_of_range_is_refused() {
    let e = Expression::Select {
        min: Box::new(Expression::Var("top.i".into())),
        max: Box::new(Expression::Var("top.i".into())),
        value: Box::new(Expression::Var("top.a".into())),
    };
    match emit_expr(&e, &ctx(&[("top.a", 4), ("top.i", 3)])) {
        Err(ExprError::Unsupported(why)) => {
            assert!(why.contains("too narrow"), "got {why:?}");
            assert!(why.contains("needs 4"), "got {why:?}");
        }
        other => panic!("expected an Unsupported error, got {other:?}"),
    }
}

/// 11.5.1 makes a part-select's width constant even where its position is
/// not, so two unrelated bounds are not a select this encoder can size.
#[test]
fn dynamic_bounds_without_a_constant_span_are_refused() {
    let e = Expression::Select {
        min: Box::new(Expression::Var("top.i".into())),
        max: Box::new(Expression::Var("top.j".into())),
        value: Box::new(Expression::Var("top.a".into())),
    };
    match emit_expr(&e, &ctx(&[("top.a", 4), ("top.i", 8), ("top.j", 8)])) {
        Err(ExprError::Unsupported(why)) => assert!(why.contains("constant"), "got {why:?}"),
        other => panic!("expected an Unsupported error, got {other:?}"),
    }
}

#[test]
fn unfolded_constant_select_bound_is_not_called_dynamic() {
    // `( select 3 ( - 3 1 ) top.a )`: an unfolded constant bound. The
    // bound is constant, so "dynamic" named the wrong cause; the message
    // has to point at the producer that left it unfolded.
    let e = Expression::Select {
        min: Box::new(Expression::Value(Value::Number(3))),
        max: Box::new(Expression::Binary {
            op: BinaryOp::Sub,
            left: Box::new(Expression::Value(Value::Number(3))),
            right: Box::new(Expression::Value(Value::Number(1))),
        }),
        value: Box::new(Expression::Var("top.a".into())),
    };
    match emit_expr(&e, &ctx(&[("top.a", 4)])) {
        Err(ExprError::Unsupported(why)) => {
            assert!(why.contains("unfolded"), "got {why:?}");
            assert!(!why.contains("dynamic"), "got {why:?}");
        }
        other => panic!("expected an Unsupported error, got {other:?}"),
    }
}

#[test]
fn x_select_bound_names_the_x() {
    let e = Expression::Select {
        min: Box::new(Expression::Value(Value::BV {
            width: 2,
            signed: false,
            bits: vec![Bit::X, Bit::X],
        })),
        max: Box::new(Expression::Value(Value::Number(0))),
        value: Box::new(Expression::Var("top.a".into())),
    };
    match emit_expr(&e, &ctx(&[("top.a", 4)])) {
        Err(ExprError::Unsupported(why)) => assert!(why.contains("x/z"), "got {why:?}"),
        other => panic!("expected an Unsupported error, got {other:?}"),
    }
}

#[test]
fn mintypmax_takes_the_typical_member() {
    let e = Expression::MinTypMax {
        min: Value::Number(1),
        typ: Value::Number(2),
        max: Value::Number(3),
    };
    let dr = lowered(&e, &[]);
    assert_eq!(dr.val, const_word(INT_WIDTH, 2));
}

// emit_expr: `call` in expression position

#[test]
fn random_lowers_to_a_known_ghost_input_per_site() {
    let a = lowered(
        &Expression::Call {
            name: "random".into(),
            args: vec![],
            site: 17,
        },
        &[],
    );
    assert_eq!(a.val, "rnd_17");
    assert_eq!(a.kwn, ones(RANDOM_WIDTH), "$random never returns x");
    assert_eq!(a.width, RANDOM_WIDTH);
}

#[test]
fn encode_declares_one_free_input_per_random_site() {
    // Two `( call random )` occurrences are independent values, so two VARs.
    let design = parse(
        "( block 0 ( initial ( := top.r ( + ( call random ) ( call random ) ) ) ) )
( declared top.r[32] )",
    );
    let smv = encode(&design).expect("encodable");
    assert_eq!(
        smv.matches("unsigned word[32]; -- $random ghost input")
            .count(),
        2,
        "expected two independent ghost inputs in:\n{smv}"
    );
}

#[test]
fn unsigned_cast_is_the_identity_under_b2() {
    let e = Expression::Call {
        name: "unsigned".into(),
        args: vec![Expression::Var("top.a".into())],
        site: 3,
    };
    let dr = lowered(&e, &[("top.a", 4)]);
    assert_eq!(dr.val, "(top$a$val & top$a$kwn)");
}

#[test]
fn signed_cast_is_rejected_rather_than_silently_dropped() {
    let e = Expression::Call {
        name: "signed".into(),
        args: vec![Expression::Var("top.a".into())],
        site: 3,
    };
    match emit_expr(&e, &ctx(&[("top.a", 4)])) {
        Err(ExprError::Unsupported(why)) => assert!(why.contains("$signed")),
        other => panic!("expected an Unsupported error, got {other:?}"),
    }
}

#[test]
fn other_system_functions_are_unsupported() {
    let e = Expression::Call {
        name: "time".into(),
        args: vec![],
        site: 3,
    };
    assert!(matches!(
        emit_expr(&e, &ctx(&[])),
        Err(ExprError::Unsupported(_))
    ));
}

/// Full-pipeline test: a clocked flip-flop with a safety assertion,
/// checked across the VAR skeleton, `emit_init` and `emit_invarspec`.
#[test]
fn example_complex_clocked_design_with_assertion() {
    let ir = "\
( block 0 ( always_ff ( event ( ( posedge top.clk ) ) ( <= top.q top.d ) ) ) )
( block 1 ( initial ( assert ( === top.q top.d ) ) ) )
( inputs top.clk[0] top.d[0] )
( declared top.q[0] )";
    let design = parse(ir);

    // VAR skeleton: dual-rail state, the single `y` slot, accumulator `a`.
    let module = encode(&design).expect("encodable");
    assert!(module.contains("top$q$val : unsigned word[1];"));
    assert!(module.contains("top$q$nba_val : unsigned word[1];"));
    assert!(module.contains("top$q$nba_pending : boolean;"));
    assert!(module.contains("p0$flag :")); // the always_ff process
    assert!(module.contains("a : boolean;")); // failed-assertion accumulator

    let init = emit_init(&design);
    assert!(init.contains("INIT"));
    assert!(init.contains("t = 0"));
    assert!(init.contains("a = FALSE"));

    // The assertion is captured by the accumulator, not lifted into its own
    // spec, so the property never mentions `top$q`.
    let inv = emit_invarspec(&design);
    assert!(inv.contains("INVARSPEC"));
    assert!(inv.contains("!a"));
    assert!(!inv.contains("top$q"));
    assert_eq!(emit_ltlspec(&design), "");
}
