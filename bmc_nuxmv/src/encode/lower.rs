//! Expression lowering: an IR [`Expression`] becomes a [`DualRail`] word
//! pair (`_val` plus its `_kwn` known-mask).
//!
//! EXT(words) — the whole module, for the reason given in [`super::rails`]: the
//! paper's `e` is scalar, and every `lower_*` here is the word-level reading
//! ¶Expressions sanctions without carrying out. EXT(xz-split) is marked per
//! site; the vocabulary is closed in [`super`].
//!
//! # Which of these functions are the paper's grammar
//!
//! The printed expression grammar is seven productions,
//!
//! ```text
//! e ::= c | v | ¬e | e ∧ e | e ∨ e | e ⊕ e | e = e
//! ```
//!
//! with `=` Verilog's case equality `===`. Four lowerings and one match arm
//! cover all of it:
//!
//! | this file | paper |
//! |---|---|
//! | [`lower_value`] | `c` |
//! | [`Expression::Var`] arm of [`lower_node`] | `v` |
//! | [`lower_unary`], `BitNot` arm | `¬e` |
//! | [`lower_bitwise`], `BitAnd` / `BitOr` / `Xor` arms | `e ∧ e`, `e ∨ e`, `e ⊕ e` |
//! | [`lower_case_compare`], `CaseEqual` arm | `e = e` (`===`) |
//!
//! [`emit_expr`], [`lower`], [`lower_node`] and [`lower_binary`] are entry
//! point and dispatch, carrying no operator of their own.
//!
//! **Everything else in this file is extension**, licensed by ¶Expressions:
//! "Additional operators can be supported by following the evaluation rules
//! stated in the standard". That is: [`lower_power`], [`lower_arith`],
//! [`lower_arith_signed`], [`lower_compare`], [`lower_compare_signed`],
//! [`lower_shift`], [`lower_logical`], [`lower_conditional`],
//! [`lower_concat`], [`lower_select`], [`lower_dynamic_select`],
//! [`lower_call`], and their helpers ([`divisor_operand`], [`safe_divisor`],
//! [`dyn_span`], [`dyn_geometry`], [`const_index`], [`const_offset`],
//! [`bad_select_bound`], [`known_zero_word`]). Two of the core functions are
//! only *partly* core, and the extension is on the arm, not the function:
//! [`lower_unary`] also carries `Negate`, `LogicNot` and the reductions, and
//! [`lower_case_compare`] also carries `CaseNotEqual` (`!==`).
//!
//! Reading order follows from that: the rows above are what the semantics
//! needs, the rest is per-operator and can wait until that operator matters.

use super::*;

/// [`DualRail`] plus the constant-folding information widening needs.
/// Constants are kept as bits so that widening a signed literal can rebuild it
/// with sign extension instead of emitting an SMV `signed()`/`extend()` dance.
#[derive(Debug, Clone)]
pub(crate) struct Lowered {
    pub(crate) val: String,
    pub(crate) kwn: String,
    pub(crate) width: usize,
    /// `Some(bits)` iff this is a compile-time 4-valued constant, MSB first.
    pub(crate) konst: Option<Vec<Bit>>,
    /// Sign-extend on widening. Only literals ever set this.
    pub(crate) signed: bool,
    /// How this pair spells an unknown bit. Carried on the value rather than
    /// read from the context at each use, so an operator with no `ExprCtx` in
    /// scope (`lower_bitwise`, `lower_shift`, ...) inherits its operands'
    /// spelling instead of guessing one.
    pub(crate) xz: XzMode,
}

impl Lowered {
    pub(crate) fn from_bits(bits: Vec<Bit>, signed: bool, xz: XzMode) -> Self {
        let width = bits.len();
        let mut val = String::with_capacity(width);
        let mut kwn = String::with_capacity(width);
        for b in &bits {
            match b {
                Bit::One => {
                    val.push('1');
                    kwn.push('1');
                }
                Bit::Zero => {
                    val.push('0');
                    kwn.push('1');
                }
                // Canonical rails: an x bit carries value 0. Under the split
                // the value bit is what tells the two unknowns apart; it is
                // the only place a `z` enters the model, since every operator
                // either forwards it positionally or answers x.
                // EXT(xz-split)
                Bit::Z if xz.is_split() => {
                    val.push('1');
                    kwn.push('0');
                }
                Bit::X | Bit::Z => {
                    val.push('0');
                    kwn.push('0');
                }
            }
        }
        Self {
            val: format!("0ub{width}_{val}"),
            kwn: format!("0ub{width}_{kwn}"),
            width,
            konst: Some(bits),
            signed,
            xz,
        }
    }

    pub(crate) fn dynamic(val: String, kwn: String, width: usize, xz: XzMode) -> Self {
        Self {
            val,
            kwn,
            width,
            konst: None,
            signed: false,
            xz,
        }
    }

    /// Force every unknown bit of the result to `x`: the obligation
    /// [`XzMode::Split`] moves off the variable leaf and onto the operators.
    ///
    /// Under the split a value bit over a `kwn` 0 means `z`, so any operator
    /// answering `x` under an unknown operand must clear it rather than let
    /// that `z` leak into a computed result. A no-op under [`XzMode::Merged`],
    /// where the leaf mask has already done it.
    ///
    /// Never applied to the operators that forward bits positionally
    /// (`select`, `concat`, a shift's data path, a `?:` arm a known condition
    /// picks): there the answer *is* the operand's own bit, `z` included. The
    /// table of which is which is in `notes-x-propagation.md`.
    pub(crate) fn x_canon(mut self) -> Self {
        // EXT(xz-split): a no-op under the paper's collapsed `x`/`z`; the whole
        // method exists to carry the masking the split moves off the leaf.
        if self.xz.is_split() {
            debug_assert!(
                self.konst.is_none(),
                "x_canon on a constant would strand `konst`, which `widen` rebuilds from"
            );
            self.val = format!("({} & {})", self.val, self.kwn);
        }
        self
    }

    /// Widen to `to` bits. Constants are rebuilt (sign-extended when the
    /// literal is signed); everything else is unsigned and so zero-extends.
    /// The known mask extends with ones, since the added value bits are known
    /// zeros.
    pub(crate) fn widen(self, to: usize) -> Self {
        if to <= self.width {
            return self;
        }
        let k = to - self.width;
        if let Some(bits) = &self.konst {
            let fill = if self.signed {
                *bits.first().unwrap_or(&Bit::Zero)
            } else {
                Bit::Zero
            };
            let mut ext = vec![fill; k];
            ext.extend_from_slice(bits);
            return Lowered::from_bits(ext, self.signed, self.xz);
        }
        let (val, kwn) = zero_extend_pair(&self.val, &self.kwn, k);
        Lowered::dynamic(val, kwn, to, self.xz)
    }

    /// Widen treating the operand as unsigned regardless of literal sign; used
    /// for shift amounts, which are always unsigned (11.4.10).
    pub(crate) fn widen_unsigned(mut self, to: usize) -> Self {
        self.signed = false;
        self.widen(to)
    }

    /// Widen an operand of a signed operator head: sign fill on both rails,
    /// whatever the literal's own `s` marker says. The *head* is what makes an
    /// operation signed (11.8.1), so the fill follows the head and not the
    /// spelling — otherwise a constant that reached the IR without its marker
    /// silently zero-extends into a large positive number.
    ///
    /// Sign-extending the *known* mask is what carries an x sign bit across the
    /// widening: its top `kwn` bit is 0, so the added `kwn` bits come out 0 and
    /// read as x. Contrast [`Lowered::widen`], whose added `kwn` bits are ones
    /// because there the added value bits are known zeros.
    pub(crate) fn widen_signed(self, to: usize) -> Self {
        if to <= self.width {
            return self;
        }
        let k = to - self.width;
        if let Some(bits) = &self.konst {
            let fill = *bits.first().unwrap_or(&Bit::Zero);
            let mut ext = vec![fill; k];
            ext.extend_from_slice(bits);
            return Lowered::from_bits(ext, true, self.xz);
        }
        Lowered::dynamic(
            sign_extend(&self.val, k),
            sign_extend(&self.kwn, k),
            to,
            self.xz,
        )
    }

    /// The value rail with every unknown bit forced to 0: canonical under
    /// [`XzMode::Merged`] already, and what a numeric reading of the rail
    /// needs under the split, where an unknown bit may carry a 1 meaning `z`.
    pub(crate) fn num(&self) -> String {
        // EXT(xz-split)
        if self.xz.is_split() {
            format!("({} & {})", self.val, self.kwn)
        } else {
            self.val.clone()
        }
    }

    /// Boolean: the operand's truth value is a known true (some known-1
    /// bit).
    pub(crate) fn is_true(&self) -> String {
        format!("({} != {})", self.num(), zeros(self.width))
    }

    /// Boolean: the operand's truth value is a known false (fully known and
    /// all zero).
    pub(crate) fn is_false(&self) -> String {
        format!(
            "(({} = {}) & ({} = {}))",
            self.kwn,
            ones(self.width),
            self.val,
            zeros(self.width)
        )
    }

    /// Boolean: every bit of the operand is known.
    pub(crate) fn all_known(&self) -> String {
        format!("({} = {})", self.kwn, ones(self.width))
    }

    /// Bind whichever rail is long enough to be worth naming to a `DEFINE`,
    /// and carry the name instead of the text ([`SharedDefines`]). Applied to
    /// every operand, so a lowering that names one twice costs one token the
    /// second time.
    pub(crate) fn share(mut self, ctx: &ExprCtx) -> Self {
        // A constant's text is its own bits: short, never nested, and
        // `widen` rebuilds it from `konst` regardless, which would strand the
        // binding.
        if self.konst.is_some() {
            return self;
        }
        // A `next(…)` may not be nested, and a binding is read wherever its
        // name appears, so hoisting one out of `RailView::Next` could move it
        // under another `next`. Nothing in the encoder lowers at that view.
        if ctx.view == RailView::Next {
            return self;
        }
        if self.val.len() > SHARE_ABOVE {
            self.val = ctx.shared.bind(&self.val);
        }
        if self.kwn.len() > SHARE_ABOVE {
            self.kwn = ctx.shared.bind(&self.kwn);
        }
        self
    }

    pub(crate) fn into_rail(self) -> DualRail {
        let xz = self.xz;
        DualRail::new(self.val, self.kwn, self.width).with_xz(xz)
    }
}

/// Lower an [`Expression`] to its dual-rail SMV pair.
///
/// Which of the lowerings below the paper actually prints, and which are the
/// extension ¶Expressions licenses: the module header's table.
///
/// `ctx` supplies the leaf widths and which copy of the state to read
/// ([`RailView`]). The x-rule each operator implements is
/// `notes-x-propagation.md`, which is normative.
///
/// Returns [`ExprError`] rather than an approximate encoding for constructs
/// with no faithful lowering (dynamic `select`, `$signed`, unknown names).
/// The caller's own expression is never bound to a name, its shape being what
/// the caller splices into a `case` arm or an `INVAR`, but any operand inside
/// it may be (see [`SharedDefines`]). Whoever emits a module built from these
/// rails must also emit [`ExprCtx::shared_defines`].
pub fn emit_expr(expr: &Expression, ctx: &ExprCtx) -> Result<DualRail, ExprError> {
    Ok(lower_node(expr, ctx)?.into_rail())
}

/// One operand: lower it, then bind it to a `DEFINE` if it is big enough
/// for a second mention of it to be worth avoiding. Every recursive descent
/// goes through here, so the sharing rule lives in one place.
pub(crate) fn lower(expr: &Expression, ctx: &ExprCtx) -> Result<Lowered, ExprError> {
    Ok(lower_node(expr, ctx)?.share(ctx))
}

pub(crate) fn lower_node(expr: &Expression, ctx: &ExprCtx) -> Result<Lowered, ExprError> {
    match expr {
        Expression::Var(name) => {
            let width = ctx
                .width_of(name)
                .ok_or_else(|| ExprError::UnknownVariable(name.clone()))?;
            let (v, k) = ctx.rails(name);
            // Canonicalisation point: mask the value rail with the known mask
            // so every rail downstream satisfies "val bit 0 where kwn bit 0".
            //
            // The split reads the state raw instead. The mask is exactly what
            // erases `z`, so under the split the state word is taken as it
            // stands, including a free input's unconstrained value bits, which
            // then denote a `z` on that input rather than junk under an `x`,
            // and are a legal state of a 4-valued wire.
            // EXT(xz-split): the variable leaf reads raw, so the fourth code
            // point survives out of the state.
            if ctx.xz.is_split() {
                return Ok(Lowered::dynamic(v, k, width, ctx.xz));
            }
            Ok(Lowered::dynamic(format!("({v} & {k})"), k, width, ctx.xz))
        }
        Expression::Value(v) => Ok(lower_value(v, ctx.xz)),
        Expression::Unary { op, expr } => lower_unary(op, expr, ctx),
        Expression::Binary { op, left, right } => lower_binary(op, left, right, ctx),
        Expression::Conditional { cond, left, right } => lower_conditional(cond, left, right, ctx),
        Expression::Select { min, max, value } => lower_select(min, max, value, ctx),
        Expression::Concat(items) => lower_concat(items, ctx),
        Expression::Resolve { kind, drivers } => lower_resolve(*kind, drivers, ctx),
        // A `(mintypmax a b c)` triple takes its typical member, which is what
        // a simulator does with no `+mindelays`/`+maxdelays` option.
        Expression::MinTypMax { typ, .. } => Ok(lower_value(typ, ctx.xz)),
        Expression::Call { name, args, site } => lower_call(name, args, *site, ctx),
    }
}

pub(crate) fn lower_value(v: &Value, xz: XzMode) -> Lowered {
    match v {
        Value::Number(n) => Lowered::from_bits(number_bits(*n), false, xz),
        Value::BV { signed, .. } => {
            // `extended_bits` zero-extends the (possibly truncated) IR body to
            // the literal's declared width; it is `Some` for every `BV`.
            let bits = v.extended_bits().unwrap_or_default();
            Lowered::from_bits(bits, *signed, xz)
        }
    }
}

pub(crate) fn lower_unary(
    op: &UnaryOp,
    inner: &Expression,
    ctx: &ExprCtx,
) -> Result<Lowered, ExprError> {
    let a = lower(inner, ctx)?;
    let w = a.width;
    let xz = ctx.xz;
    Ok(match op {
        // The `& kwn` is already the x-canonicalisation the split needs, so
        // this head takes no `x_canon`.
        UnaryOp::BitNot => {
            Lowered::dynamic(format!("((!{}) & {})", a.val, a.kwn), a.kwn.clone(), w, xz)
        }
        UnaryOp::Negate => {
            let known = a.all_known();
            Lowered::dynamic(
                ite(&known, &format!("(-{})", a.val), &zeros(w)),
                ite(&known, &ones(w), &zeros(w)),
                w,
                xz,
            )
        }
        UnaryOp::LogicNot => {
            let t = a.is_true();
            let f = a.is_false();
            Lowered::dynamic(word1(&f), word1(&format!("({f} | {t})")), 1, xz)
        }
        // `all_one` reads the value rail as bits that are 1, so it takes the
        // numeric rail: a `z` bit is not a 1.
        UnaryOp::ReduceAnd => {
            let all_one = format!("({} = {})", a.num(), ones(w));
            let any_known_zero = format!("(({} & (!{})) != {})", a.kwn, a.val, zeros(w));
            Lowered::dynamic(
                word1(&all_one),
                word1(&format!("({all_one} | {any_known_zero})")),
                1,
                xz,
            )
        }
        UnaryOp::ReduceOr => {
            let any_one = a.is_true();
            let known = a.all_known();
            Lowered::dynamic(
                word1(&any_one),
                word1(&format!("({any_one} | {known})")),
                1,
                xz,
            )
        }
        // Parity is an xor chain over bit extractions; the operand string is
        // repeated once per bit, and reductions are narrow in practice.
        UnaryOp::ReduceXor => {
            let known = word1(&a.all_known());
            let parity = (0..w)
                .map(|i| format!("{}[{i}:{i}]", paren(&a.val)))
                .collect::<Vec<_>>()
                .join(" xor ");
            // The parity reads raw value bits, but only under `known`, which
            // is false whenever any bit is x or z, so no `z` reaches it.
            Lowered::dynamic(format!("(({parity}) & {known})"), known, 1, xz)
        }
    })
}

/// Wrap in parentheses unless already a single parenthesised group. The naive
/// first/last-character test is sound here because every rail this module
/// produces is either an atomic token (an identifier or a word constant) or a
/// fully parenthesised group; no rail is ever emitted as a bare infix chain.
pub(crate) fn paren(s: &str) -> String {
    if s.starts_with('(') && s.ends_with(')') {
        s.to_string()
    } else {
        format!("({s})")
    }
}

pub(crate) fn lower_binary(
    op: &BinaryOp,
    left: &Expression,
    right: &Expression,
    ctx: &ExprCtx,
) -> Result<Lowered, ExprError> {
    use BinaryOp::*;
    let a = lower(left, ctx)?;
    let b = lower(right, ctx)?;
    Ok(match op {
        Add | Sub | Times | Div | Mod => {
            let w = a.width.max(b.width);
            lower_arith(op, a.widen(w), b.widen(w), w, ctx)
        }
        BitAnd | BitOr | Xor => {
            let w = a.width.max(b.width);
            lower_bitwise(op, a.widen(w), b.widen(w), w)
        }
        Equal | NotEqual | LessThan | LessThanEqual | GreaterThan | GreaterThanEqual => {
            let w = a.width.max(b.width);
            lower_compare(op, a.widen(w), b.widen(w), w)
        }
        CaseEqual | CaseNotEqual => {
            let w = a.width.max(b.width);
            lower_case_compare(op, a.widen(w), b.widen(w))
        }
        LogicAnd | LogicOr => lower_logical(op, &a, &b),
        LeftShift | RightShift => lower_shift(op, a, b),
        // Same shapes as the unsigned twins above and the same x-rules; what
        // differs is the sign fill on the operand widening and the `signed()`
        // cast around the operation itself.
        DivSigned | ModSigned => {
            let w = a.width.max(b.width);
            lower_arith_signed(op, a.widen_signed(w), b.widen_signed(w), w, ctx)
        }
        LessThanSigned | LessThanEqualSigned | GreaterThanSigned | GreaterThanEqualSigned => {
            let w = a.width.max(b.width);
            lower_compare_signed(op, a.widen_signed(w), b.widen_signed(w))
        }
        // 11.4.10: `>>>` reads only its left operand's signedness; the shift
        // amount is self-determined and always unsigned, so this is
        // [`lower_shift`] with an arithmetic shift underneath.
        RightShiftSigned => lower_shift(op, a, b),
        // No operand widening: the exponent is self-determined, so the two
        // operands keep their own widths and the result takes the base's.
        Power => lower_power(a, b, ctx)?,
    })
}

/// `**`, which nuXmv has no operator for, unrolled by square-and-multiply
/// Three things fix the shape:
///
/// * The result takes the left operand's width and every stage truncates to
///   it. nuXmv's fixed-width `*` does that for free — multiplication modulo
///   2^w is a ring homomorphism, so truncating per stage and truncating a wide
///   product once agree. Reading it the other way is the silent wrong answer:
///   `15 ** 10` is `1` in four bits and `0xac61` in sixteen.
/// * Word poison lets the chain run on the value rails alone, with the known
///   rail a single guard. **Departure:** Table 11-4's `1 ** x` and `x ** 0`
///   exceptions are not taken, because simulators answer x on both and the
///   corpus witnesses (`br_gh7.v`, `pr2909386{a,b}.v`) expect x.
/// * A negative exponent never arrives — there is no signed reading of this
///   head, so `sv2vs` refuses a signed exponent rather than let it read as a
///   large positive number.
///
/// Sharing is what makes the unrolling bounded. Each stage squares the
/// accumulator, so a tree — all the IR itself can spell — mentions it twice
/// per stage and costs 2^`b.width` multiplications; naming each stage in
/// [`SharedDefines`] costs `b.width` of them.
pub(crate) fn lower_power(a: Lowered, b: Lowered, ctx: &ExprCtx) -> Result<Lowered, ExprError> {
    if ctx.view == RailView::Next {
        // A binding is read wherever its name appears, so hoisting one out from
        // under `next(...)` could move it under a different `next`: the reason
        // [`Lowered::share`] declines there too. Without binding this lowering
        // is exponential, so it refuses instead of silently blowing up.
        return Err(ExprError::Unsupported(
            "`**` under a next-state view".into(),
        ));
    }
    let w = a.width;
    let one = const_word(w, 1);
    // Named once each: the base is mentioned by every stage that multiplies by
    // it, the exponent by every stage that tests a bit of it. A constant's text
    // is its own bits, which is short and not worth a name (as in `share`).
    let named = |l: &Lowered| match l.konst {
        Some(_) => l.val.clone(),
        None => ctx.shared.bind(&l.val),
    };
    let base = named(&a);
    let exponent = named(&b);

    // MSB-first. `acc` is `None` while the running value is still the literal
    // 1, so the opening `1 * 1` and `1 * base` stages collapse instead of being
    // emitted for nuXmv to fold away, which is what keeps `x ** 2` two
    // multiplications rather than `b.width` of them.
    let bits = b.konst.as_deref();
    let mut acc: Option<String> = None;
    for k in (0..b.width).rev() {
        let squared = acc.map(|t| ctx.shared.bind(&format!("({t} * {t})")));
        // An x bit is taken as clear: the `good` guard below already selects
        // the all-x result whenever the exponent has one, so the chain's value
        // under it is never observed.
        acc = match bits.map(|bs| bs[b.width - 1 - k]) {
            Some(Bit::Zero) | Some(Bit::X) | Some(Bit::Z) => squared,
            Some(Bit::One) => Some(match squared {
                Some(t) => ctx.shared.bind(&format!("({t} * {base})")),
                None => base.clone(),
            }),
            None => {
                let s = squared.unwrap_or_else(|| one.clone());
                let set = format!("({}[{k}:{k}] = 0ub1_1)", paren(&exponent));
                Some(ctx.shared.bind(&ite(&set, &format!("({s} * {base})"), &s)))
            }
        };
    }

    let good = format!("({} & {})", a.all_known(), b.all_known());
    Ok(Lowered::dynamic(
        ite(&good, &acc.unwrap_or(one), &zeros(w)),
        ite(&good, &ones(w), &zeros(w)),
        w,
        a.xz,
    ))
}

/// Clause 11.4.3, and 11.4.1 for the zero divisor. The word poison is a
/// word-level `case`, never a per-bit mask; [`safe_divisor`] and the `good`
/// guard between them carry the divisor rule.
pub(crate) fn lower_arith(
    op: &BinaryOp,
    a: Lowered,
    b: Lowered,
    w: usize,
    ctx: &ExprCtx,
) -> Lowered {
    let smv = match op {
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Times => "*",
        BinaryOp::Div => "/",
        BinaryOp::Mod => "mod",
        _ => unreachable!("lower_arith called with a non-arithmetic operator"),
    };
    let divides = matches!(op, BinaryOp::Div | BinaryOp::Mod);
    // A divisor whose value rail is the literal zero must not reach nuXmv as a
    // divisor at all: the whole expression is the x-result already.
    if divides && known_zero_word(&b) {
        return Lowered::from_bits(vec![Bit::X; w], false, a.xz);
    }
    let rhs = if divides {
        divisor_operand(&b, w, ctx)
    } else {
        b.val.clone()
    };
    let mut good = format!("({} & {})", a.all_known(), b.all_known());
    if divides {
        good = format!("({good} & ({} != {}))", b.val, zeros(w));
    }
    // Guarded by `good`, which is false under any unknown operand bit, so the
    // raw `val` rails never carry a `z` into the arithmetic, and the x-result
    // is the canonical all-zero pair. Word poison is the same in both modes.
    Lowered::dynamic(
        ite(&good, &format!("({} {smv} {rhs})", a.val), &zeros(w)),
        ite(&good, &ones(w), &zeros(w)),
        w,
        a.xz,
    )
}

/// True when `l`'s value rail is the literal all-zeros word: every bit is a
/// constant 0, x or z (x/z carry value 0 under canonical rails). Reading an
/// x/z bit as a zero is safe for `/` and `%`, whose answer is all-x either
/// way.
pub(crate) fn known_zero_word(l: &Lowered) -> bool {
    l.konst
        .as_ref()
        .is_some_and(|bits| !bits.iter().any(|b| matches!(b, Bit::One)))
}

/// The divisor as nuXmv may see it, under `ctx`'s [`DivisorEncoding`]: either
/// [`safe_divisor`]'s inline bit trick or a hoisted [`OpaqueDivisors`] `VAR`.
/// Both are `b` wherever `b` is non-zero, and neither is ever zero.
pub(crate) fn divisor_operand(b: &Lowered, w: usize, ctx: &ExprCtx) -> String {
    match ctx.divisors {
        DivisorEncoding::BitTrick => safe_divisor(b, w),
        DivisorEncoding::Opaque => ctx.opaque.bind(&b.val, w),
    }
}

/// The divisor as nuXmv may see it: `b` where `b` is non-zero, 1 where it is,
/// written without a conditional, as `b | is_zero(b)`.
///
/// nuXmv rejects a model whose `/` or `mod` it can fold to a zero divisor, and
/// it does that folding through conditionals: it will reach a zero divisor
/// down an arm whose own guard excludes zero. So neither a guard around the
/// division (`case b != 0 : a / b; ...`) nor a guarded divisor
/// (`a / (case b != 0 : b; TRUE : 1; esac)`) survives model build; both were
/// measured failing on nuXmv 2.2.0, as was `b | word1(b = 0)`. Only an
/// expression with no arm to evaluate out of context does, which is what the
/// bit trick below buys:
///
/// * `-b` is `2^w - b`, so `b | -b` has its top bit set for every non-zero
///   `b` (either `b` already has it, or `2^w - b > 2^(w-1)`), and is `0` only
///   for `b = 0`;
/// * so `(!(b | -b)) >> (w-1)` is `1` exactly when `b` is zero, `0` otherwise;
/// * `b | that` is therefore `b` when `b != 0`, `1` when `b = 0`, and, visibly
///   to nuXmv without any case analysis, never `0`.
///
/// The substituted `1` is never observed: [`lower_arith`]'s `good` guard
/// already selects the all-x result on exactly the divisors this rewrites.
pub(crate) fn safe_divisor(b: &Lowered, w: usize) -> String {
    let d = paren(&b.val);
    let top = const_word(bit_len(w), w - 1);
    format!("({d} | ((!({d} | (-{d}))) >> {top}))")
}

/// Clause 11.4.1, signed heads. `/s` and `%s` are [`lower_arith`] with a
/// `signed()` cast around the operation and nothing else changed — same
/// x-rules.
///
/// nuXmv 2.2.0's signed `/` and `mod` happen to agree with the LRM on
/// truncation direction, remainder sign and the `INT_MIN / -1` wrap. That is a
/// property of the solver, not a guarantee: it is pinned live by
/// `signed_operators_match_the_lrm_answers_in_nuxmv`.
///
/// [`safe_divisor`] still applies, unchanged: it is bit arithmetic on the
/// unsigned rail, so it reproduces the divisor's bits exactly whenever the
/// divisor is non-zero, and the `1` it substitutes for zero is never observed
/// because `good` already selects the all-x result there.
pub(crate) fn lower_arith_signed(
    op: &BinaryOp,
    a: Lowered,
    b: Lowered,
    w: usize,
    ctx: &ExprCtx,
) -> Lowered {
    let smv = match op {
        BinaryOp::DivSigned => "/",
        BinaryOp::ModSigned => "mod",
        _ => unreachable!("lower_arith_signed called with a non-arithmetic operator"),
    };
    if known_zero_word(&b) {
        return Lowered::from_bits(vec![Bit::X; w], false, a.xz);
    }
    let rhs = divisor_operand(&b, w, ctx);
    let good = format!(
        "({} & {} & ({} != {}))",
        a.all_known(),
        b.all_known(),
        b.val,
        zeros(w)
    );
    Lowered::dynamic(
        ite(
            &good,
            &format!("unsigned(signed({}) {smv} signed({rhs}))", a.val),
            &zeros(w),
        ),
        ite(&good, &ones(w), &zeros(w)),
        w,
        a.xz,
    )
}

/// Clause 11.4.4, signed heads. `<s` `<=s` `>s` `>=s`: [`lower_compare`] with
/// both value rails read through `signed()`. The `kwn` rails are not cast:
/// they are masks, compared for all-ones, and a sign has nothing to say about
/// them.
pub(crate) fn lower_compare_signed(op: &BinaryOp, a: Lowered, b: Lowered) -> Lowered {
    let smv = match op {
        BinaryOp::LessThanSigned => "<",
        BinaryOp::LessThanEqualSigned => "<=",
        BinaryOp::GreaterThanSigned => ">",
        BinaryOp::GreaterThanEqualSigned => ">=",
        _ => unreachable!("lower_compare_signed called with a non-relational operator"),
    };
    let known = format!("({} & {})", a.all_known(), b.all_known());
    let cmp = format!("(signed({}) {smv} signed({}))", a.val, b.val);
    Lowered::dynamic(word1(&format!("({known} & {cmp})")), word1(&known), 1, a.xz)
}

/// Clause 11.4.8. Under [`XzMode::Split`] `&` and `|` need
/// [`Lowered::x_canon`] on the way out, or the raw `val` rail carries an
/// operand's `z` into the non-absorbed positions (`1 & z`, `0 | z`). `^`
/// already masks with its own `kwn`.
pub(crate) fn lower_bitwise(op: &BinaryOp, a: Lowered, b: Lowered, w: usize) -> Lowered {
    let xz = a.xz;
    match op {
        // The known-mask terms need no `num()`: each already conjoins the
        // operand's own `kwn`, which is 0 on a `z` bit either way.
        BinaryOp::BitAnd => Lowered::dynamic(
            format!("({} & {})", a.val, b.val),
            format!(
                "(({} & {}) | ({} & (!{})) | ({} & (!{})))",
                a.kwn, b.kwn, a.kwn, a.val, b.kwn, b.val
            ),
            w,
            xz,
        )
        .x_canon(),
        BinaryOp::BitOr => Lowered::dynamic(
            format!("({} | {})", a.val, b.val),
            format!(
                "(({} & {}) | ({} & {}) | ({} & {}))",
                a.kwn, b.kwn, a.kwn, a.val, b.kwn, b.val
            ),
            w,
            xz,
        )
        .x_canon(),
        BinaryOp::Xor => {
            let kwn = format!("({} & {})", a.kwn, b.kwn);
            Lowered::dynamic(format!("(({} xor {}) & {kwn})", a.val, b.val), kwn, w, xz)
        }
        _ => unreachable!("lower_bitwise called with a non-bitwise operator"),
    }
}

/// Clauses 11.4.4 / 11.4.5, at the conservative reading: any x bit in either
/// operand gives `1'bx`, where the LRM would let a mismatch on a known bit
/// decide `==` anyway. Sound, and `notes-x-propagation.md` records it as a
/// tightening not yet taken.
pub(crate) fn lower_compare(op: &BinaryOp, a: Lowered, b: Lowered, _w: usize) -> Lowered {
    let smv = match op {
        BinaryOp::Equal => "=",
        BinaryOp::NotEqual => "!=",
        BinaryOp::LessThan => "<",
        BinaryOp::LessThanEqual => "<=",
        BinaryOp::GreaterThan => ">",
        BinaryOp::GreaterThanEqual => ">=",
        _ => unreachable!("lower_compare called with a non-relational operator"),
    };
    let known = format!("({} & {})", a.all_known(), b.all_known());
    let cmp = format!("({} {smv} {})", a.val, b.val);
    Lowered::dynamic(word1(&format!("({known} & {cmp})")), word1(&known), 1, a.xz)
}

/// Clause 11.4.5. The one head that reads the `kwn` rail as data.
///
/// The *same text* is right in both modes because it asks whether the two are
/// the same code point, and the modes differ in how many code points there
/// are. Under [`XzMode::Merged`] there are three, so `1'bx === 1'bz` answers
/// `1'b1` where Table 11-11 says `1'b0` — the merge's one defect, tracked in
/// `notes-x-propagation.md`. Under [`XzMode::Split`] there are four and the
/// comparison *is* the table.
pub(crate) fn lower_case_compare(op: &BinaryOp, a: Lowered, b: Lowered) -> Lowered {
    let same = format!("(({} = {}) & ({} = {}))", a.val, b.val, a.kwn, b.kwn);
    let val = match op {
        BinaryOp::CaseEqual => word1(&same),
        BinaryOp::CaseNotEqual => word1(&format!("(!{same})")),
        _ => unreachable!("lower_case_compare called with a non-case-equality operator"),
    };
    Lowered::dynamic(val, ones(1), 1, a.xz)
}

/// Clause 11.4.7, absorbing cases included.
pub(crate) fn lower_logical(op: &BinaryOp, a: &Lowered, b: &Lowered) -> Lowered {
    let (at, af) = (a.is_true(), a.is_false());
    let (bt, bf) = (b.is_true(), b.is_false());
    match op {
        BinaryOp::LogicAnd => Lowered::dynamic(
            word1(&format!("({at} & {bt})")),
            word1(&format!("({af} | {bf} | ({at} & {bt}))")),
            1,
            a.xz,
        ),
        BinaryOp::LogicOr => Lowered::dynamic(
            word1(&format!("({at} | {bt})")),
            word1(&format!("({at} | {bt} | ({af} & {bf}))")),
            1,
            a.xz,
        ),
        _ => unreachable!("lower_logical called with a non-logical operator"),
    }
}

/// Clause 11.4.10. Three encoding details: it is the *unknown* mask that
/// shifts, not the known mask (`kwn' = !((!kwn) << amt)`); the amount is
/// clamped to `0` when `>= width`, which is Verilog's answer there anyway; and
/// nuXmv bounds a shift by the amount's *declared width*, so an amount the
/// clamp already keeps legal can still need a wider datum to shift in.
///
/// nuXmv 2.2.0 accepts `a >> b` with `a : word[w]`, `b : word[k]` only when
/// `2^k - 1 <= w` — the widest value `k` bits admit, not the widest the clamp
/// lets through. `k = bit_len(w - 1)` is the narrowest that still holds every
/// legal amount `0..w-1`, and it satisfies the bound exactly when `w` is a
/// power of two or one below one; for every other `w` (5, 6, 9..14, 17..30,
/// 33..62, ...) the datum is widened to `2^k - 1` bits for the shift and
/// truncated straight back. The widening is value-preserving — sign fill for
/// `>>s`, zero fill otherwise — so the low `w` bits are unchanged.
///
/// nuXmv only performs the check on a model that has an `ASSIGN` section; the
/// `VAR`/`DEFINE`/`INVARSPEC` models in `expr_nuxmv.rs` do not trigger it, so
/// `a_variable_shift_amount_typechecks_under_an_assign` is the falsifier here.
pub(crate) fn lower_shift(op: &BinaryOp, a: Lowered, b: Lowered) -> Lowered {
    // The signed `>>s` is this same lowering with an arithmetic shift
    // underneath: same x-rules, same clamp, two differences called out below.
    let arith = matches!(op, BinaryOp::RightShiftSigned);
    let smv = match op {
        BinaryOp::LeftShift => "<<",
        BinaryOp::RightShift | BinaryOp::RightShiftSigned => ">>",
        _ => unreachable!("lower_shift called with a non-shift operator"),
    };
    let w = a.width;
    let amt_known = b.all_known();
    // Compare/clamp in a width that can hold `w` itself.
    let cw = b.width.max(bit_len(w));
    let bx = b.widen_unsigned(cw);
    let too_big = format!("({} >= {})", bx.val, const_word(cw, w));
    // The clamp below bounds the amount at `w - 1`, so that is what has to fit.
    let narrow = bit_len(w - 1);
    // The datum nuXmv needs to accept a `narrow`-bit amount, `w` when it is
    // already wide enough. The fill follows the shift's own signedness, not the
    // operand's `s` marker: `>>s` shifts the extension bits back in, so a
    // logical shift that sign-filled would shift in copies of the sign bit.
    let sw = ((1usize << narrow) - 1).max(w);
    let a = if sw == w {
        a
    } else if arith {
        a.widen_signed(sw)
    } else {
        a.widen_unsigned(sw)
    };
    // Difference 1: an over-wide arithmetic right shift is not all zeros:
    // every bit ends up a copy of the sign bit, which shifting by `w - 1`
    // already gives. So it saturates the amount instead of zeroing the result,
    // and needs no `too_big` case of its own below.
    let saturated = if arith {
        const_word(cw, w - 1)
    } else {
        zeros(cw)
    };
    let clamped = format!("{}[{}:0]", ite(&too_big, &saturated, &bx.val), narrow - 1);
    // Difference 2: the shift is applied through a `signed()` cast, so nuXmv
    // fills from the top bit rather than with zeros.
    let shifted = |rail: &str| {
        let e = if arith {
            format!("unsigned(signed({rail}) {smv} {clamped})")
        } else {
            format!("({rail} {smv} {clamped})")
        };
        if sw == w {
            e
        } else {
            format!("{e}[{}:0]", w - 1)
        }
    };
    // Shifting the unknown mask arithmetically is what carries an unknown sign
    // bit across `>>s`: the mask's own top bit is 1 exactly when the sign bit
    // is unknown, so the vacated positions inherit that unknown-ness.
    let val = if arith {
        shifted(&a.val)
    } else {
        ite(&too_big, &zeros(w), &shifted(&a.val))
    };
    let shifted_mask = format!("(!{})", shifted(&format!("(!{})", a.kwn)));
    let kwn = if arith {
        shifted_mask
    } else {
        ite(&too_big, &ones(w), &shifted_mask)
    };
    // The data path forwards bits positionally, so a `z` shifts like any other
    // bit and no `x_canon` applies — the arithmetic fill included, since it
    // comes from the sign bit's own value.
    Lowered::dynamic(
        ite(&amt_known, &val, &zeros(w)),
        ite(&amt_known, &kwn, &zeros(w)),
        w,
        a.xz,
    )
}

/// Clause 11.4.11, Table 11-20.
pub(crate) fn lower_conditional(
    cond: &Expression,
    left: &Expression,
    right: &Expression,
    ctx: &ExprCtx,
) -> Result<Lowered, ExprError> {
    let c = lower(cond, ctx)?;
    let a = lower(left, ctx)?;
    let b = lower(right, ctx)?;
    let w = a.width.max(b.width);
    let a = a.widen(w);
    let b = b.widen(w);
    let (ct, cf) = (c.is_true(), c.is_false());
    let merge_kwn = format!("({} & {} & (!({} xor {})))", a.kwn, b.kwn, a.val, b.val);
    // Only the merge arm takes the split's mask. A picked arm is forwarded
    // raw, `z` and all; masking the whole `case` instead would eat that `z`.
    let merge_val = match ctx.xz {
        // EXT(xz-split)
        XzMode::Split => format!("({} & {} & {merge_kwn})", a.val, b.val),
        XzMode::Merged => format!("({} & {})", a.val, b.val),
    };
    Ok(Lowered::dynamic(
        format!(
            "(case {ct} : {}; {cf} : {}; TRUE : {merge_val}; esac)",
            a.val, b.val
        ),
        format!(
            "(case {ct} : {}; {cf} : {}; TRUE : {merge_kwn}; esac)",
            a.kwn, b.kwn
        ),
        w,
        ctx.xz,
    ))
}

/// Clause 11.4.12. IR order is most-significant first, which is also nuXmv
/// `::` order.
pub(crate) fn lower_concat(items: &[Expression], ctx: &ExprCtx) -> Result<Lowered, ExprError> {
    join_concat(items, ctx)?.ok_or_else(|| ExprError::Unsupported("empty concatenation".into()))
}

/// One concatenation operand, `None` when it has no bits. 11.4.12.1 gives a
/// zero replication no bits and ignores it, and sv2vs spells it `( concat )`;
/// zero width propagates outwards, since a concatenation of nothing but such
/// operands is itself of size zero.
fn lower_operand(e: &Expression, ctx: &ExprCtx) -> Result<Option<Lowered>, ExprError> {
    match e {
        Expression::Concat(items) => join_concat(items, ctx),
        _ => lower(e, ctx).map(Some),
    }
}

/// The bits `items` contribute, `None` when they contribute none. The refusal
/// belongs to the caller: a zero-width operand is legal, a zero-width *result*
/// is not.
fn join_concat(items: &[Expression], ctx: &ExprCtx) -> Result<Option<Lowered>, ExprError> {
    let mut parts = Vec::with_capacity(items.len());
    for e in items {
        parts.extend(lower_operand(e, ctx)?);
    }
    if parts.is_empty() {
        return Ok(None);
    }
    let width = parts.iter().map(|p| p.width).sum();
    let join = |f: fn(&Lowered) -> &String| {
        parts
            .iter()
            .map(|p| f(p).clone())
            .collect::<Vec<_>>()
            .join(" :: ")
    };
    Ok(Some(Lowered::dynamic(
        format!("({})", join(|p| &p.val)),
        format!("({})", join(|p| &p.kwn)),
        width,
        ctx.xz,
    )))
}

/// Clause 6.6, the resolution of a multiply-driven net: one entry of the net
/// kind's table per bit, over drivers that are the per-driver ghosts sv2vs
/// renames each contribution's target to.
///
/// Folded pairwise from the left. Every table in 6.6 is commutative and
/// associative — 6.6.1 is the join of the lattice `z < {0,1} < x`, and
/// `wand`/`wor` are Kleene `∧`/`∨` with `z` as the identity — so the order the
/// drivers arrive in cannot change the answer. Each step is `share`d, which is
/// what keeps a wide net's resolution linear in the driver count rather than
/// squaring the accumulated text.
pub(crate) fn lower_resolve(
    kind: NetKind,
    drivers: &[Expression],
    ctx: &ExprCtx,
) -> Result<Lowered, ExprError> {
    let mut parts = Vec::with_capacity(drivers.len());
    for d in drivers {
        parts.push(lower(d, ctx)?);
    }
    let Some(w) = parts.iter().map(|p| p.width).max() else {
        return Err(ExprError::Unsupported(
            "`resolve` with no driver: a net's value is the resolution of at least one".into(),
        ));
    };
    let mut it = parts.into_iter().map(|p| p.widen(w));
    let mut acc = it.next().expect("a non-empty `parts` has a first element");
    for b in it {
        acc = resolve_pair(kind, &acc, &b, w).share(ctx);
    }
    Ok(acc)
}

/// One entry of a 6.6 table, per bit, over two drivers already widened to `w`.
///
/// The two modes divide the table in one place. `core` is the table restricted
/// to `{0,1,x}` — all of it the merge can express, and the whole of it under
/// [`XzMode::Merged`], where there is no `z` code point for the other half to
/// act on. The split adds the `z` row and column, which in every one of the
/// three tables says the same thing: **a `z` driver contributes nothing**, so
/// the other driver's rails pass through unchanged, `z` included when both
/// drivers are `z`.
///
/// Canonicality survives: the only pairing whose value rail is 1 over a `kwn`
/// of 0 is `z` against `z`, which is the one answer that must spell `z`.
fn resolve_pair(kind: NetKind, a: &Lowered, b: &Lowered, w: usize) -> Lowered {
    let xz = a.xz;
    let split = xz.is_split();
    // 6.6.1 restricted to `{0,1,x}`: known and equal, or x. Per bit, which is
    // the table — a disagreement on one bit does not poison the others.
    let agree = format!("({} & {} & (!({} xor {})))", a.kwn, b.kwn, a.val, b.val);
    let core = match kind {
        NetKind::Wire => Lowered::dynamic(format!("({agree} & {})", a.val), agree.clone(), w, xz),
        // 6.6.2's two tables *are* the 4-valued `&`/`|` on `{0,1,x}`,
        // absorbing cells included, so the operators already carry them.
        NetKind::WAnd => lower_bitwise(&BinaryOp::BitAnd, a.clone(), b.clone(), w),
        NetKind::WOr => lower_bitwise(&BinaryOp::BitOr, a.clone(), b.clone(), w),
    };
    if !split {
        return core;
    }
    // EXT(xz-split): the `z` row and column of all three tables.
    let az = format!("({} & (!{}))", a.val, a.kwn);
    let bz = format!("({} & (!{}))", b.val, b.kwn);
    let (nz_a, nz_b) = (format!("(!{az})"), format!("(!{bz})"));
    let neither = format!("({nz_a} & {nz_b})");
    let kwn = format!(
        "(({az} & {}) | ({nz_a} & {bz} & {}) | ({neither} & {}))",
        b.kwn, a.kwn, core.kwn
    );
    let val = format!(
        "(({az} & {}) | ({nz_a} & {bz} & {}) | ({neither} & {}))",
        b.val, a.val, core.val
    );
    Lowered::dynamic(val, kwn, w, xz)
}

/// Constant-fold a select bound. `None` for anything that is not a fully-known
/// literal; a dynamic bound is not lowered (see [`lower_select`]).
pub(crate) fn const_index(e: &Expression) -> Option<usize> {
    let Expression::Value(v) = e else { return None };
    match v {
        Value::Number(n) => Some(*n),
        Value::BV { .. } => {
            let bits = v.extended_bits()?;
            let mut acc: usize = 0;
            for b in bits {
                acc = acc.checked_mul(2)?;
                match b {
                    Bit::One => acc += 1,
                    Bit::Zero => {}
                    // An x/z in a bound is not a constant index.
                    Bit::X | Bit::Z => return None,
                }
            }
            Some(acc)
        }
    }
}

/// True when no leaf of `e` can change at run time: every leaf is a literal.
/// Separates "the producer left a constant unfolded" from "this is a run-time
/// index", which are different failures with different fixes.
pub(crate) fn is_static(e: &Expression) -> bool {
    match e {
        Expression::Value(_) | Expression::MinTypMax { .. } => true,
        Expression::Var(_) | Expression::Call { .. } => false,
        Expression::Binary { left, right, .. } => is_static(left) && is_static(right),
        Expression::Unary { expr, .. } => is_static(expr),
        Expression::Conditional { cond, left, right } => {
            is_static(cond) && is_static(left) && is_static(right)
        }
        Expression::Select { min, max, value } => {
            is_static(min) && is_static(max) && is_static(value)
        }
        Expression::Concat(items) => items.iter().all(is_static),
        // A resolution over literals folds like any other operator; nothing
        // reads it as a bound today, and answering `false` would only mislabel
        // the failure.
        Expression::Resolve { drivers, .. } => drivers.iter().all(is_static),
    }
}

/// Why [`const_index`] refused a bound whose leaves are all literals: the one
/// case left now that a run-time bound is lowered ([`lower_dynamic_select`]).
/// An x/z bound is a value the position rule has no answer for; anything else
/// here is arithmetic over constants that the producer should have folded, and
/// naming it dynamic would point at the wrong fix.
pub(crate) fn bad_select_bound(min: &Expression, max: &Expression) -> String {
    let literal = |e: &Expression| matches!(e, Expression::Value(_));
    if literal(min) && literal(max) {
        "select bound with x/z bits".into()
    } else {
        "select bound is a constant expression left unfolded by the producer".into()
    }
}

/// Clause 11.5.1. The IR spells a part-select
/// `( select <bound> <bound> <value> )` with the two bounds in *source* order
/// (`x[3:0]` and `x[0:3]` both occur), so low/high are recovered by
/// `min`/`max`, never by position.
///
/// A bound that is not a constant literal is a dynamic select and goes to
/// [`lower_dynamic_select`], unless both bounds are static, in which case the
/// producer left a constant unfolded and [`bad_select_bound`] says so.
///
/// Caveat inherited from the IR: sv2vs emits raw slang bit indices, while
/// `( declared v[N] )` only carries a width. A non-zero-based declaration
/// (`logic [7:4] v`) needs rebasing that isn't done, so such a select lands
/// in the out-of-range paths above rather than silently reading wrong bits.
pub(crate) fn lower_select(
    min: &Expression,
    max: &Expression,
    value: &Expression,
    ctx: &ExprCtx,
) -> Result<Lowered, ExprError> {
    let (Some(a), Some(b)) = (const_index(min), const_index(max)) else {
        if is_static(min) && is_static(max) {
            return Err(ExprError::Unsupported(bad_select_bound(min, max)));
        }
        return lower_dynamic_select(min, max, value, ctx);
    };
    let (lo, hi) = (a.min(b), a.max(b));
    let width = hi - lo + 1;
    let inner = lower(value, ctx)?;
    if lo >= inner.width {
        // Fully out of range ⇒ all x.
        return Ok(Lowered::from_bits(vec![Bit::X; width], false, ctx.xz));
    }
    if hi >= inner.width {
        // Spliced rather than refused, so that a constant position answers
        // what the run-time one at the same position answers; see
        // [`lower_dynamic_select`], which gets this from padding instead.
        let gap = hi - inner.width + 1;
        let inside = inner.width - lo;
        return Ok(Lowered::dynamic(
            format!(
                "({} :: {}[{}:{lo}])",
                zeros(gap),
                paren(&inner.val),
                inner.width - 1
            ),
            format!(
                "({} :: {}[{}:{lo}])",
                zeros(gap),
                paren(&inner.kwn),
                inner.width - 1
            ),
            gap + inside,
            ctx.xz,
        ));
    }
    // Positional forwarding, so a selected `z` bit stays `z`. The
    // out-of-range fills above are zeros on both rails, which is `x`.
    Ok(Lowered::dynamic(
        format!("{}[{hi}:{lo}]", paren(&inner.val)),
        format!("{}[{hi}:{lo}]", paren(&inner.kwn)),
        width,
        ctx.xz,
    ))
}

// Dynamic selects
//
// The grammar always allowed `select ~ expr ~ expr ~ expr`; what a run-time
// bound needs from the encoder is a width argument, not a new form. Two facts
// make it lowerable:
//
//  * the width is constant even when the position is not, so the two bounds
//    always differ by a constant. The producer writes the pair as `E` and
//    `( + E <w-1> )` and [`dyn_span`] recovers `w`;
//  * 11.5.1's out-of-range rules are exactly what a shift out of an x-padded
//    copy of the word computes, with no case analysis over positions. Pad
//    `w-1` unknown bits on each side of the `n`-bit word, bias the position by
//    the same `w-1`, and every window that touches the word at all lands
//    inside the padded one; the bits that fall on padding come back x on their
//    own, because the padding's known-mask is zero.
//
// Both halves of that turn on reading the bound as a two's-complement
// position at its own emitted width: `x[i -: 4]` at `i = 1` must reach two
// bits below position 0, and it is the producer's job (`emitDynamicBound` in
// sv2vs) to have widened `i` far enough that no correction wraps.
// [`dyn_geometry`] states that contract as a width check and refuses IR that
// does not meet it, rather than reading a wrapped bound as a valid position.

/// The low bound and the constant width of a dynamic select. `None` when the
/// two bounds are not `E` and `( + E <k> )` in either order; the span is then
/// not a constant this encoder can see, and there is no width to select.
pub(crate) fn dyn_span<'a>(
    min: &'a Expression,
    max: &'a Expression,
) -> Option<(&'a Expression, usize)> {
    if min == max {
        // A plain bit-select: sv2vs emits the one bound twice.
        return Some((min, 1));
    }
    if let Some(k) = const_offset(max, min) {
        return Some((min, k + 1));
    }
    if let Some(k) = const_offset(min, max) {
        return Some((max, k + 1));
    }
    None
}

/// `k` where `e` is syntactically `( + <base> <k> )`, for this `base`.
pub(crate) fn const_offset(e: &Expression, base: &Expression) -> Option<usize> {
    let Expression::Binary {
        op: BinaryOp::Add,
        left,
        right,
    } = e
    else {
        return None;
    };
    if **left == *base {
        const_index(right)
    } else if **right == *base {
        const_index(left)
    } else {
        None
    }
}

/// Name `body` in the shared `DEFINE` pool when it is long enough to be worth
/// it. Same two exemptions as [`Lowered::share`]: nothing is hoisted out of a
/// `next(…)`, and a short body costs more as a name than as itself.
pub(crate) fn bind_if_long(ctx: &ExprCtx, body: &str) -> String {
    if ctx.view == RailView::Next || body.len() <= SHARE_ABOVE {
        return body.to_string();
    }
    ctx.shared.bind(body)
}

/// What a dynamic select of `w` bits out of an `n`-bit word needs at run time,
/// shared by the read ([`lower_dynamic_select`]) and the write
/// ([`Model::targets`]) side so the two cannot drift on the out-of-range rule.
pub(crate) struct DynSelect {
    /// The window touches the word and the bound is fully known. Outside it
    /// a read is all x and a write has no effect (11.5.1).
    pub(crate) guard: String,
    /// Position within the padded word, clamped to `0` outside `guard` so
    /// nuXmv never sees a shift amount at or beyond the width: the same
    /// clamp [`lower_shift`] applies, and for the same reason.
    pub(crate) amt: String,
    /// Padding on each side of the word: `w - 1` unknown bits.
    pub(crate) pad: usize,
    /// Padded width, `n + 2(w-1)`.
    pub(crate) m: usize,
}

impl DynSelect {
    /// `rail` padded to [`m`](Self::m) bits. The padding is zeros on both
    /// rails, which is canonically x: value 0, known 0.
    pub(crate) fn pad_rail(&self, rail: &str) -> String {
        if self.pad == 0 {
            return paren(rail);
        }
        format!("({} :: {} :: {})", zeros(self.pad), rail, zeros(self.pad))
    }
}

/// Resolve a dynamic select's position into a [`DynSelect`], or refuse.
///
/// The one refusal here is the producer contract: the bound has to be wide
/// enough that a position outside `0 ..= n-1` stays outside once biased. With
/// `2^(width-1) > m`, every in-range biased position is below `2^(width-1)`
/// and every out-of-range one is either above `m - w` or (having wrapped past
/// zero, i.e. being negative) at or above `2^(width-1)`; one unsigned
/// comparison separates them. A narrower bound cannot be widened here, since
/// zero-extending would read a negative position as a large positive one, so
/// it is refused instead of approximated.
pub(crate) fn dyn_geometry(
    lo: &Expression,
    n: usize,
    w: usize,
    ctx: &ExprCtx,
) -> Result<DynSelect, ExprError> {
    let pad = w - 1;
    let m = n + 2 * pad;
    let pos = lower(lo, ctx)?.share(ctx);
    let need = bit_len(m) + 1;
    if pos.width < need {
        return Err(ExprError::Unsupported(format!(
            "dynamic select bound is {} bits, too narrow to be out-of-range safe \
             for {w} bits of a {n}-bit value (needs {need}): the producer must \
             widen the position before emitting it",
            pos.width
        )));
    }
    let pw = pos.width;
    let biased = if pad == 0 {
        pos.val.clone()
    } else {
        bind_if_long(ctx, &format!("({} + {})", pos.val, const_word(pw, pad)))
    };
    let guard = bind_if_long(
        ctx,
        &format!(
            "({} & ({biased} <= {}))",
            pos.all_known(),
            const_word(pw, m - w)
        ),
    );
    let narrow = bit_len(m);
    let amt = format!("{}[{}:0]", ite(&guard, &biased, &zeros(pw)), narrow - 1);
    Ok(DynSelect { guard, amt, pad, m })
}

/// Clause 11.5.1, run-time position: `w` bits starting at a bound only the
/// model checker knows. Shift the x-padded word down by the biased position
/// and take the low `w` bits; outside the guard the whole result is x.
pub(crate) fn lower_dynamic_select(
    min: &Expression,
    max: &Expression,
    value: &Expression,
    ctx: &ExprCtx,
) -> Result<Lowered, ExprError> {
    let Some((lo, w)) = dyn_span(min, max) else {
        return Err(ExprError::Unsupported(
            "dynamic select bounds are not `E` and `( + E <constant> )`: 11.5.1 \
             makes a part-select's width constant, and the encoder needs to see it"
                .into(),
        ));
    };
    let inner = lower(value, ctx)?.share(ctx);
    let g = dyn_geometry(lo, inner.width, w, ctx)?;
    let window = |rail: &str| format!("({} >> {})[{}:0]", g.pad_rail(rail), g.amt, w - 1);
    Ok(Lowered::dynamic(
        ite(&g.guard, &window(&inner.val), &zeros(w)),
        ite(&g.guard, &window(&inner.kwn), &zeros(w)),
        w,
        ctx.xz,
    ))
}

/// A `call` in expression position. `$random`: one unconstrained ghost input
/// per call site, named `rnd_<site>` and declared by [`encode`]; it is
/// nondeterministic but known, so its `kwn` rail is all ones. `$unsigned(e)`
/// is the identity. `$signed(e)` is not lowered: it is a signedness cast on a
/// non-constant that the all-unsigned word model cannot express, and silently
/// treating it as the identity would change `/`, `%` and the relationals.
pub(crate) fn lower_call(
    name: &str,
    args: &[Expression],
    site: SiteId,
    ctx: &ExprCtx,
) -> Result<Lowered, ExprError> {
    match name {
        "random" => Ok(Lowered::dynamic(
            random_input_name(site),
            ones(RANDOM_WIDTH),
            RANDOM_WIDTH,
            ctx.xz,
        )),
        "unsigned" if args.len() == 1 => lower(&args[0], ctx),
        "signed" => Err(ExprError::Unsupported(
            "$signed cast (all IR words are unsigned)".into(),
        )),
        other => Err(ExprError::Unsupported(format!(
            "system function `${other}` in expression position"
        ))),
    }
}

/// The ghost-input name for one `$random` call site.
pub(crate) fn random_input_name(site: SiteId) -> String {
    format!("rnd_{site}")
}

/// Every `$random` call site in the design, so [`encode`] can declare one free
/// input per site.
pub(crate) fn random_sites(design: &Design) -> BTreeSet<SiteId> {
    fn in_expr(e: &Expression, out: &mut BTreeSet<SiteId>) {
        match e {
            Expression::Call { name, args, site } => {
                if name == "random" {
                    out.insert(*site);
                }
                args.iter().for_each(|a| in_expr(a, out));
            }
            Expression::Binary { left, right, .. } => {
                in_expr(left, out);
                in_expr(right, out);
            }
            Expression::Unary { expr, .. } => in_expr(expr, out),
            Expression::Conditional { cond, left, right } => {
                in_expr(cond, out);
                in_expr(left, out);
                in_expr(right, out);
            }
            Expression::Select { min, max, value } => {
                in_expr(min, out);
                in_expr(max, out);
                in_expr(value, out);
            }
            Expression::Concat(items) => items.iter().for_each(|i| in_expr(i, out)),
            Expression::Resolve { drivers, .. } => drivers.iter().for_each(|d| in_expr(d, out)),
            Expression::Var(_) | Expression::Value(_) | Expression::MinTypMax { .. } => {}
        }
    }
    fn in_stmt(s: &Statement, out: &mut BTreeSet<SiteId>) {
        match s {
            Statement::Skip => {}
            Statement::Assertion(e) => in_expr(e, out),
            Statement::BlockingAssign { left, right }
            | Statement::NonBlockingAssign { left, right } => {
                in_expr(left, out);
                in_expr(right, out);
            }
            Statement::Call { args, .. } => args.iter().for_each(|a| in_expr(a, out)),
            Statement::IfThenElse {
                cond,
                then_branch,
                else_branch,
            } => {
                in_expr(cond, out);
                in_stmt(then_branch, out);
                in_stmt(else_branch, out);
            }
            Statement::Delay { time, stmt } => {
                in_expr(time, out);
                in_stmt(stmt, out);
            }
            Statement::Event { items, stmt } => {
                items.iter().for_each(|i| in_expr(&i.expr, out));
                in_stmt(stmt, out);
            }
            Statement::List(ss) => ss.iter().for_each(|s| in_stmt(s, out)),
            Statement::While { cond, body } | Statement::DoWhile { cond, body } => {
                in_expr(cond, out);
                in_stmt(body, out);
            }
            Statement::Forever { body } => in_stmt(body, out),
            Statement::Finish => {}
        }
    }
    let mut out = BTreeSet::new();
    for b in &design.blocks {
        match b {
            Block::Initial { stmt, .. } | Block::Procedural { stmt, .. } => in_stmt(stmt, &mut out),
            Block::ContAssign { left, right, .. } => {
                in_expr(left, &mut out);
                in_expr(right, &mut out);
            }
        }
    }
    out
}
