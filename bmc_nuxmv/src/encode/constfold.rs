//! Constant folding over closed terms; prunes atomic-chain branches.
//!
//! EXT(words) — the whole module, as in [`super::lower`]: a [`ConstRail`] is a
//! word of bits where the paper has one 𝔹. EXT(xz-split) is deliberately
//! *absent* here, and the doc comment on [`ConstRail`] says why the mode is not
//! threaded through.

use super::*;

/// A closed term folded to a constant: the same `(val, kwn)` bit pair
/// [`Lowered`] carries, evaluated here instead of emitted.
///
/// Used only by [`const_branch_arm`], and through it only by
/// [`in_run_successors`]. It is not a second [`emit_expr`]:
/// each case mirrors one `lower_*` arm bit for bit, and every operator not
/// listed folds to `None`, which falls back to contributing both arms and is
/// therefore always safe. It emits nothing, so no IR, golden or SMV output
/// depends on it.
///
/// Carries no [`XzMode`]. A `z` bit is read here as `(val 0, kwn 0)`, the
/// merged spelling, and every operator folded below answers `x` for a `z`
/// operand, so that reading is the split's own answer after
/// [`x_canon`](Lowered::x_canon). The
/// operators where the two modes disagree, `===`, `!==` and `?:`, are exactly
/// the ones that fold to `None`. Do not add one of them here without threading
/// the mode through: this fold prunes atomic-chain branches, so a wrong answer
/// is a wrong model rather than a wrong diagnostic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConstRail {
    /// Value rail, MSB first. Canonical, as [`Lowered::from_bits`]: an x/z
    /// bit carries value 0.
    pub(crate) val: Vec<bool>,
    /// Known rail, MSB first.
    pub(crate) kwn: Vec<bool>,
    /// Sign-extend on widening. Literals only, exactly as [`Lowered::signed`]:
    /// every operator below returns an unsigned result, just as
    /// [`Lowered::dynamic`] does.
    pub(crate) signed: bool,
}

impl ConstRail {
    pub(crate) fn from_bits(bits: &[Bit], signed: bool) -> Self {
        ConstRail {
            val: bits.iter().map(|b| *b == Bit::One).collect(),
            kwn: bits
                .iter()
                .map(|b| matches!(b, Bit::One | Bit::Zero))
                .collect(),
            signed,
        }
    }

    /// A 1-bit result: the fold of [`word1`].
    pub(crate) fn word1(val: bool, kwn: bool) -> Self {
        ConstRail {
            val: vec![val],
            kwn: vec![kwn],
            signed: false,
        }
    }

    pub(crate) fn width(&self) -> usize {
        self.val.len()
    }

    /// [`Lowered::widen`] for a constant: the fill is the sign bit for a
    /// signed literal (which may itself be x) and a known zero otherwise.
    pub(crate) fn widen(&self, to: usize) -> Self {
        if to <= self.width() {
            return self.clone();
        }
        let k = to - self.width();
        let (fill_val, fill_kwn) = if self.signed {
            (
                self.val.first().copied().unwrap_or(false),
                self.kwn.first().copied().unwrap_or(true),
            )
        } else {
            (false, true)
        };
        let extend = |fill: bool, bits: &[bool]| {
            let mut out = vec![fill; k];
            out.extend_from_slice(bits);
            out
        };
        ConstRail {
            val: extend(fill_val, &self.val),
            kwn: extend(fill_kwn, &self.kwn),
            signed: self.signed,
        }
    }

    /// [`Lowered::is_true`]: some known-1 bit.
    pub(crate) fn is_true(&self) -> bool {
        self.val.iter().any(|&b| b)
    }

    /// [`Lowered::is_false`]: fully known and all zero.
    pub(crate) fn is_false(&self) -> bool {
        self.all_known() && !self.is_true()
    }

    pub(crate) fn all_known(&self) -> bool {
        self.kwn.iter().all(|&b| b)
    }
}

/// Fold a closed [`Expression`]. `None` for a variable leaf, a call, or any
/// operator this evaluator does not implement: arithmetic, comparison,
/// shifts, `select` and `concat` are all left to `emit_expr`.
pub(crate) fn const_eval(e: &Expression) -> Option<ConstRail> {
    match e {
        Expression::Value(v) => const_value(v),
        Expression::MinTypMax { typ, .. } => const_value(typ),
        Expression::Unary { op, expr } => const_unary(op, &const_eval(expr)?),
        Expression::Binary { op, left, right } => {
            const_binary(op, &const_eval(left)?, &const_eval(right)?)
        }
        _ => None,
    }
}

/// A literal leaf, folded: [`lower_value`] read back off its own `konst`,
/// so the leaf case cannot drift from the emitted one.
///
/// The [`XzMode`] is immaterial here and only here: `konst` is the literal's
/// own bits either way, and the mode decides only the rail text this discards.
/// It is immaterial for the fold as a whole for a stronger reason; see the
/// note on [`ConstRail`].
pub(crate) fn const_value(v: &Value) -> Option<ConstRail> {
    let l = lower_value(v, XzMode::Merged);
    Some(ConstRail::from_bits(&l.konst?, l.signed))
}

/// [`lower_unary`], folded.
pub(crate) fn const_unary(op: &UnaryOp, a: &ConstRail) -> Option<ConstRail> {
    Some(match op {
        UnaryOp::BitNot => ConstRail {
            val: a.val.iter().zip(&a.kwn).map(|(v, k)| !*v && *k).collect(),
            kwn: a.kwn.clone(),
            signed: false,
        },
        UnaryOp::LogicNot => ConstRail::word1(a.is_false(), a.is_false() || a.is_true()),
        UnaryOp::ReduceAnd => {
            let all_one = a.val.iter().all(|&v| v);
            let any_known_zero = a.kwn.iter().zip(&a.val).any(|(k, v)| *k && !*v);
            ConstRail::word1(all_one, all_one || any_known_zero)
        }
        UnaryOp::ReduceOr => ConstRail::word1(a.is_true(), a.is_true() || a.all_known()),
        UnaryOp::ReduceXor => {
            let known = a.all_known();
            let parity = a.val.iter().filter(|&&v| v).count() % 2 == 1;
            ConstRail::word1(parity && known, known)
        }
        // Two's complement under word poison: arithmetic is out of scope.
        UnaryOp::Negate => return None,
    })
}

/// [`lower_binary`], folded: the bitwise and logical operators only.
pub(crate) fn const_binary(op: &BinaryOp, a: &ConstRail, b: &ConstRail) -> Option<ConstRail> {
    use BinaryOp::*;
    Some(match op {
        // Widened to `max(lw, rw)`, then per-bit. Mirrors [`lower_bitwise`].
        BitAnd | BitOr | Xor => {
            // `(a_val, a_kwn, b_val, b_kwn) -> (val, kwn)` for one bit.
            let per_bit: fn(bool, bool, bool, bool) -> (bool, bool) = match op {
                BitAnd => |av, ak, bv, bk| (av && bv, (ak && bk) || (ak && !av) || (bk && !bv)),
                BitOr => |av, ak, bv, bk| (av || bv, (ak && bk) || (ak && av) || (bk && bv)),
                Xor => |av, ak, bv, bk| ((av != bv) && ak && bk, ak && bk),
                _ => unreachable!("const_binary's bitwise arm reached with {op:?}"),
            };
            let w = a.width().max(b.width());
            let (a, b) = (a.widen(w), b.widen(w));
            let (mut val, mut kwn) = (Vec::with_capacity(w), Vec::with_capacity(w));
            for i in 0..w {
                let (v, k) = per_bit(a.val[i], a.kwn[i], b.val[i], b.kwn[i]);
                val.push(v);
                kwn.push(k);
            }
            ConstRail {
                val,
                kwn,
                signed: false,
            }
        }
        // Self-determined truth values. Mirrors [`lower_logical`].
        LogicAnd => ConstRail::word1(
            a.is_true() && b.is_true(),
            a.is_false() || b.is_false() || (a.is_true() && b.is_true()),
        ),
        LogicOr => ConstRail::word1(
            a.is_true() || b.is_true(),
            a.is_true() || b.is_true() || (a.is_false() && b.is_false()),
        ),
        // Arithmetic, comparison, case comparison and shifts: not folded.
        _ => return None,
    })
}

/// The arm a `Branch` on `cond` takes, when that is decidable at encode time:
/// `Some(true)` for the `then` arm, `Some(false)` for the `else` arm, `None`
/// when the condition is open, unfoldable, or an x truth value.
///
/// This is `emit_trans`'s own choice folded, the same [`Lowered::is_true`]
/// over the same term. Agreeing with it is the whole safety argument:
/// the stage bound must bound the run the emitted model actually takes.
///
/// The x case deliberately folds nothing. [`Lowered::is_true`] sends an x
/// truth value down the `else` arm, but contributing both arms is a superset
/// of whatever that policy is, so the fold stays right if it ever changes.
pub(crate) fn const_branch_arm(cond: &Expression) -> Option<bool> {
    let c = const_eval(cond)?;
    match (c.is_true(), c.is_false()) {
        (true, _) => Some(true),
        (_, true) => Some(false),
        _ => None,
    }
}
