# X-propagation per operator — IEEE 1800-2023 reference

The encoder's x-rules, one line per operator class with its LRM clause, so that
`emit_expr` does not have to be re-derived from the LRM text. The exact answers
are pinned by the ~35 nuXmv-checked constant cases in `encode/tests/expr.rs` and
`encode/tests/expr_nuxmv.rs`; this file is the map, they are the oracle.

Deliberately outside the paper's scope: the paper (¶Expressions) formalizes
4-valued logic only for the scalar boolean ops `¬ ∧ ∨ ⊕` and defers the rest
to *"the evaluation rules stated in the standard"*. This is that deferral
written out.

**Conventions.** The paper merges `x` and `z`, and treats both as the single
unknown `x`. Rail model = dual-rail `val`/`kwn` (`kwn=0` ⇒ that bit is `x`),
word-level.

The merge is lossless for every clause-11 table below **except `===`/`!==`**,
which is the one operator whose x and z columns differ, it makes them
participate and match only themselves. So the encoder answers `1'bx === 1'bz`
with `1'b1` where 1800-2023 Table 11-11 says `1'b0`, and the same defect
reaches `case` through §12.5.1's exact bit match. The corpus witness is
`case3.8D.v`, under "What `--split-xz` removed" in
`../artefact/loow/MISMATCH.md`. Do not read the merge as free below without
checking that line — nor without the
`resolve` section at the end, whose clause-6.6 tables the merge also cannot
express.

**Both spellings exist**, as `XzMode` / `vs_bmc --split-xz`, and the merge is
the default because it is what the paper prints. The split gives `z` the rail
pair `(val 1, kwn 0)` that canonicality had made unreachable, so it costs no
state; what it costs is the canonical-rails invariant, and therefore an
obligation on this file's own tables:

| this file says | the split needs |
|---|---|
| the answer is `x` under any unknown operand | the value rail masked on the way out (`Lowered::x_canon`), a `z` operand must not leak into the result |
| the bits are *forwarded* (`select`, `concat`, shift data, a `?:` arm a known condition picks, an assignment) | nothing: the `z` is the answer |
| the operator reads `kwn` as data (`===`, `!==`) | nothing: comparing both rails is Table 11-11 once the code points are the four values |

Every row below is annotated where the two modes differ. Where it is not, they
agree, which is the whole content of the claim that the merge is lossless
elsewhere.

## The distinction that matters

Two structurally different propagation classes. This is the one thing not
derivable from a bitwise mask:

- Per-bit, an `x` in bit *i* affects only result bit *i*, and may even be
  absorbed by a known controlling value.
- **Word-level poison**, a *single* `x` bit *anywhere* in an operand forces the
  *entire* result word to `x`. All arithmetic, all relational, `==`/`!=`, and
  shift-*amount* unknowns.

## Per-bit

- **Bitwise `& | ^ ^~`** (11.4.8): per-bit tables with absorbing cells,
  `&` gives a known `0` if either bit is a known `0`; `|` gives a known `1` if
  either bit is a known `1`; `^`/`^~` have no absorbing value, so any `x` bit
  yields an `x` bit. Signedness affects only width extension of the shorter
  operand, not the x-rule. *Split:* the non-absorbed cells (`1 & z`, `0 | z`)
  are `x`, so `&` and `|` take the mask; `^` already carries its own.
- **Unary `~`** (11.4.8): `~x = x` and `~z = x`; passes `kwn` through unchanged,
  and its existing `& kwn` on the value rail is already the split's mask.
- **Reductions `& ~& | ~| ^ ~^`** (11.4.9): left-fold the corresponding bitwise
  table over all bits -> 1 bit, same absorbing behaviour (reduction `&` is `0` if
  **any** bit is a known `0`, etc.). `~&`/`~|`/`~^` invert the result. *Split:*
  these read the value rail as *bits that are 1*, so a `z` bit must be masked
  out of that reading first, `&(1z11)` is `x`, not `1`.
- **Concatenation / replication** (11.4.12): pure bit juxtaposition, introduces
  no new `x`; each result bit copies its source bit's rails, a `z` included,
  under either mode. The replication count must be a constant non-`x` value
  (11.4.12.1), so it never carries an unknown.
- Bit-/part-select (11.5.1): a dynamic bit-select `a[i]` whose index is out
  of bounds *or* has any `x` bit reads as `x`, an unknown *index* poisons the
  bit even when the data is fully known. A part-select fully out of range is
  all-`x`; partially out of range is `x` for the out-of-range bits and real data
  for the rest. In-range, known-index selects just forward the data bits.

## Word-level poison

- **Arithmetic `+ - * / % **`, unary `-`/`+`** (11.4.3): the master rule is
  *"if any operand bit value is the unknown value x or the high-impedance value
  z, then the entire result value shall be x"*, **one `x` bit poisons the whole
  result word**. Do not derive this from a bitwise mask. Extra all-`x` cases with
  fully known operands: `/` or `%` by zero; `0 ** (negative)`. (`x ** 0` is
  `1`; the other Table 11-4 special rows are known values.) Signedness (11.4.3.1)
  changes the numeric interpretation and width, not the x-rule.
- **Relational `< > <= >=`** (11.4.4): any `x` bit in either operand ⇒ 1-bit
  result `x`.
- **`==` / `!=`** (11.4.5): `1'bx` when the relation is ambiguous due to `x`
  bits. A mismatch on a *known* bit is decisive, so two known-unequal words still
  give a known `0`; the conservative default ("any operand `x` ⇒ `x`") is sound.
- **Shifts `<< >> <<< >>>`** (11.4.10): any `x` in the **shift amount** ⇒ entire
  result unknown, poison driven by the amount, not the data. With a known
  amount the data bits (including `x` data bits) shift positionally; vacated
  positions fill with `0`, or with the sign bit for arithmetic `>>>` on signed.
  The right operand is always unsigned. *Split:* the data path forwards, so a
  `z` shifts like any other bit and an arithmetic fill from a `z` sign bit is
  `z` (11.8.2), the same rule `sv2vs`'s materialized sign fill obeys, which
  spells it as a replication of the sign bit (`concat`, forwarding) rather than
  as `-(sign_bit)`. Arithmetic cannot express it: the negation's own row below
  poisons the whole word, so a `z` sign bit filled with `x`. `extend.v` was the
  witness, see `../artefact/loow/MISMATCH.md`.

## X-aware (result is always known, or absorbing)

- **`===` / `!==`** (11.4.5): x and z *participate* in the comparison and must
  match; the result *"shall always be a known value"*. So it compares **both
  rails** bit-for-bit, the one comparison that reads `kwn` as data, and
  therefore the one the x/z merge above gets wrong (`x === z` yields 1, not 0).
  The lowering is the *same text* in both modes; what differs is how many
  values the two rails spell.
- **`==?` / `!=?`** (11.4.6): `x`/`z` in the right operand is a wildcard;
  uncovered `x` in the left may still give `1'bx`. Check the IR even carries this
  before implementing, it lowers to a masked `===`.
- **Logical `! && || -> <->`** (11.4.7): operate on the truth value (a `z` bit
  is not a 1, so *split:* the truth test masks first), yielding `1'b0`/`1'b1`,
  or `1'bx` when ambiguous, with absorbing
  cases, a known-false operand makes `&&` a known `0`, a known-true operand
  makes `||` a known `1`, and `!x = x`. `->` ≡ `!a || b`; `<->` ≡
  `(a->b) && (b->a)`. Short-circuiting is a simulation evaluation-order rule and
  does not change the symbolic value table.
- **Conditional `?:`** (11.4.11, Table 11-20): a known condition picks its
  arm outright. An ambiguous condition evaluates both arms and merges
  bit-by-bit, a result bit is known only where both arms agree on the same known
  value, every other pair gives `x`. Arms are width-extended to a common width
  first. *Split:* the picked arm is forwarded whole, `z` and all; the **merge
  arm alone** takes the mask, because Table 11-20's `z` row and column are `x`
  throughout, `z` against `z` included, which the equivalence test the clause
  puts ahead of the table does not rescue (11.4.5's *logical* equivalence is
  `==`, which is `x` here and not `1`).

## Not an operator: `resolve`

`( resolve wire|wand|wor <driver>+ )` is not in 1800-2023's clause 11 at all —
it is clause 6.6, the value a net shows when several drivers drive it, and its
three tables are transcribed in `encode/tests/resolve.rs` and checked cell by
cell in nuXmv. It is listed here because it is the one head whose *whole point*
is the distinction this file's conventions collapse:

| | merged | split |
|---|---|---|
| `wire` (Table 6-2) | agreeing known drivers win, else `x` — per bit | the same, plus `z` yielding to any driven value, and `z` against `z` staying `z` |
| `wand`/`wor` (Table 6-3/6-4) | bitwise `&`/`\|`, which *are* those tables once `z` is `x` | `&`/`\|` no longer serve: `1` wand `z` is `1` where bitwise `&` answers `x` |

So the merge is **not** lossless here either, and unlike `===` the loss is not
confined to one operator's answer: a tristate bus resolves to `x` in every
state. `con_tri.v` is the corpus witness.

**Conservative default.** Where a rule above is not yet implemented, treating any
unknown operand bit as `x` and propagating is sound. The absorbing tables,
the `===`/`!==` both-rail compare and the `?:` merge are *tightenings*,
correctness optimizations, not prerequisites. The word-level poison rules are the
ones you must not loosen into a per-bit mask.

Under the split that default has one extra clause, and it is not symmetric:
an unimplemented or unconsidered rule must fall back to `x`, never to `z`.
Leaking a `z` is not a conservative approximation in either direction, it is a
different value, and `===` will say so.
