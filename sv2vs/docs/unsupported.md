# What sv2vs refuses, and why

The translator is deliberately conservative: anything it cannot represent
faithfully in the IR throws, with a source location, rather than emitting an
approximation. There is exactly one exception, and it is the next section.
Translation coverage is therefore the regression pass rate, and a rejection
climb is usually honesty rather than regression — see
[`testing.md`](testing.md).

Every refusal message names the **source construct** (`` `wait` ``,
`type 'real' has no IR representation`, `continuous-assign delay`), never a
slang AST kind, so that a cause census over a corpus run groups by construct.
Negative tests live in `reject/`, run by `scripts/regression_reject.sh`.

## The one approximation: bounded unrolling

A `for` loop whose init, bound or step only evaluates at **run time** has no
constant trip count, and the IR's statement forms are a tree with flat position
indices that no backward edge fits. It is unrolled to 16 copies, each guarded by
the loop's own condition, followed by one more guard that asserts false:

```
( ls <init>
     ( if <bound> ( ls <body> <step> ) )   x 16
     ( if <bound> ( assert 1'b0 ) ) )
```

- Faithful for every execution of at most 16 iterations. The guard is the
  source's own condition, re-read each copy, and the loop variable is written by
  the init and step legs rather than folded.
- **Loud, not wrong**, past 16: the trailing guard fires exactly when a
  seventeenth iteration would have run, so an exhausted unrolling reaches nuXmv
  as a violated `INVARSPEC !a` rather than as silently dropped iterations. An
  x/z bound does not fire it — 12.7.1 reads x/z as zero, a loop that ended.

Two costs. The IR carries no reason on an `assert`, so a fired exhaustion guard
is indistinguishable in the verdict from a design's own failing assertion; only
the counterexample says which. And the copies cost BMC depth whether or not they
execute, so a three-iteration run-time loop is 68 positions deep.

### Loops as IR constructs (`--loops`)

Off by default, so the emitted IR is byte-identical without it. Under it every
loop keeps its backward edge instead:

| source | IR |
|---|---|
| `while (e) S` | `( while e S )` |
| `do S while (e)` | `( dowhile e S )` |
| `forever S` | `( forever S )` |
| `for (i; e; s) S` | `( ls i ( while e ( ls S s ) ) )` |
| `for (i; ; s) S` | `( ls i ( forever ( ls S s ) ) )` |
| `repeat (n) S` | unchanged, still unrolled |

A conservative extension rather than a new semantics: the paper's `nxt_σ(i)` is
already a state-dependent successor over locations, so a loop is a `nxt` that
points backwards — no new state component, no new `step` rule, no new status.
It removes the approximation entirely (no copy count, so no exhaustion assert)
and is *cheaper* in BMC depth, spending a micro-step per iteration actually run
rather than on each of 16 guards.

Three things it costs:

- **A loop that never parks cannot be atomic.** `--simulator-order` puts every
  position of a process into one `( atomic … )` set, so a back edge with no
  delay or event control on it would make the composed transition run forever.
  Refused with `does not terminate` rather than dropping the edge from the set,
  since the two readings disagree about mid-loop scheduling. A loop whose body
  parks (`forever #10 clk = ~clk;`) is unaffected.
- **A zero-delay spin warns.** No exit and no timing control leaves the process
  permanently ready, so time never advances. Emitted, not refused — the IR says
  what the source says, and a bounded proof over it comes out vacuous rather
  than wrong.
- **A user call in a loop guard is refused.** A call expansion is hoisted before
  the statement, which for a guard re-read every iteration would run it once.

`repeat` is the one loop kind the flag does not change: a native one needs a
counter, and a `repeat` count is not a variable the source declares. Supplying
one means the translator inventing state, which was declined. A constant count
is unrolled exactly; a non-constant one stays refused.

## Refused before translation: slang's own diagnostics

Nothing below is reached unless the input is **legal SystemVerilog**. `main`
gates on `compilation.getAllDiagnostics()` — parsing *and* elaboration — and
refuses the file if any diagnostic `isError()`. There is no `error:` line,
because the reason is slang's.

An elaboration error leaves the value it attaches to **missing** from an
otherwise walkable AST, so translating anyway invents a design. `output [31:0] x
= 1` is illegal (23.2.2.4); slang drops the `= 1`, and the IR that came out
started `x` at x and then violated the file's own `if (x !== 1)` self-check — a
counterexample manufactured from an input slang had already rejected.

Severity is slang's default for the code, so the lint family stays non-fatal:
`WidthTruncate`, `WidthExpand`, `SignConversion`, `RangeOOB`, `IntBoolConv`,
`CaseDefault`, `UnconnectedInputPort` and the rest flag legal code and keep
translating.

## Out of subset — no IR form at all

- procedural continuous assignment: `assign` / `deassign` / `force` / `release`
- `case … inside`; min:typ:max expressions
- `$time`, `$realtime`; file I/O; strings, reals, integers
- `join`, `wait`, `disable`, the `event` type
- `while`, `do…while`, `forever` — **only without `--loops`**
- switch-level gate primitives (`*mos`, `tran*`, `bufif*`/`notif*`,
  `pullup`/`pulldown`) and user-defined primitives. The basic logic gates
  (`and`/`or`/`xor`/`nand`/`nor`/`xnor`/`buf`/`not`) *are* lowered
- **multi-dimensional instance arrays**. The naming generalises; the per-element
  port slicing does not. slang's connections for a nested array stride by the
  *outer* dimension's count, so `leaf u [2:0][1:0] (x)` on a six-bit `x` reaches
  positions 0,1,3,4,6,7 — the wrong bits, and two past the end
- an unpacked array or memory **as a subroutine argument**. LRM 13.5.1 copy-in
  and copy-out are one assignment per argument, and the actual need not be a
  name, so there is nothing to scalarize the copy into. A *local* is different
  and does scalarize, one frame name per element

## Rejected because the IR cannot represent them faithfully

### Nets and drivers

| shape | why |
|---|---|
| a multiply-driven net whose drivers cannot each be **named**: an output/inout port connection as a driver, a concatenation target (`assign {x, w} = …`), or overlapping but unequal ranges | resolution renames each driver's target; none of these has a single renameable lhs. Unequal ranges are a genuinely per-bit resolution the word-level form cannot express, and widening to the union would invent a driver |
| a connected port whose declaration carries an initializer | the port has no name of its own (see [`naming-contract.md`](naming-contract.md)), so there is nothing for the initializer to attach to. Dropping it lost a whole *driver* in the `output out; wire out = e;` shape, leaving the parent's net at x forever |
| resolved net kinds: `triand`, `trior`, `tri0`, `tri1`, `trireg`, `supply0`, `supply1`, `interconnect`, user-defined nettypes; `tri`/`uwire` with several drivers | every one turns on `z` yielding to a driven value, which the merge of x and z cannot express |
| net delays; net and continuous-assign drive strengths | strengths only matter when they arbitrate between drivers, which is precisely where dropping them changes the answer: `supply1` beats `pull1` where the wire table gives x |
| continuous-assign delay (`assign #N a = b;`) | the `assign` block has no timing slot, and this needs the inertial-cancellation ghost state ruled out for net delay |
| gate delay and gate drive strength | a basic gate lowers to that same `assign` block and inherits both refusals |
| a gate terminal wider than one bit | LRM 28.4 makes every terminal scalar; slang binds a wider connection through a narrowing conversion the IR drops, so the emitted assign would silently be as wide as the net |
| an array of a multi-output gate (`buf b[1:0] (n1, n2, d);`) | slang reads it as two 3-terminal bufs each driving both nets; the array-of-instances rule reads it as two 2-terminal bufs. Single-output gate arrays are lowered |

Disjoint constant bit ranges were never a conflict, and several *procedural*
writers to one variable stay fine — `initial clk = 0;` beside
`always #5 clk = ~clk;` is ordinary Verilog.

### Timing and assertions

| shape | why |
|---|---|
| intra-assignment timing (`a = #5 b;`, `a <= #3 b;`, `a = @(posedge clk) b;`) | the IR has no form for timing inside an assignment; dropping it is structurally clean output and so invisible to every corpus script |
| event control inside an `initial` block | — |
| `assume (c);` | an assumption constrains the model; as an `assert` it becomes something to prove, so a deliberately restrictive assumption comes back VIOLATED with nothing wrong |
| `cover (c);` | a cover point asks about reachability and its failure carries no defect claim; as an obligation, one merely hard to reach reads as a bug |
| `assert (c) A; else B;` | the action is a whole statement. `assert (c) flag = 1;` left `flag` at 1 in every simulator and at 0 in the IR |
| `assert #0 (c);`, `assert final (c);` | LRM 16.4 checks these in the observed region and cancels on re-execution in the same time step; a plain `( assert c )` is checked at the micro-step it sits in — the mid-settling reading `#0` exists to avoid |

A bare `assert (c);` is untouched. `assume` and `cover` are addable and nothing
here forecloses it — both have a direct nuXmv reading — but the IR has no head
to lower them to, so the refusal is what keeps it honest until someone wants
them.

### Selects and indices

| shape | why |
|---|---|
| a non-constant bound in a `[msb:lsb]` part-select (`x[i:0]`) | 11.5.1 requires both bounds constant; it is the one select shape whose *width* moves with its bound, so there is nothing constant to select. The indexed form `x[i +: 4]` is lowered |
| a constant packed-array index out of range (`v[4]` of `logic [3:0][3:0] v`) | reading one yields x, but a folded `4 * 4` names bits 19:16 — not "outside `v`" but a different place. A non-constant index is not refused: the encoder applies 11.5.1's out-of-range rules at run time |
| an unpacked array index with an effect (`mem[f()]`) | the read writes the index once per node of its mux tree and twice in the range guard, so an effect inside it would be recorded many times over |
| a select of a whole dimension (`m[0]` where `m` is `reg [7:0] m [0:1][0:2]`) | scalarization names elements, not rows: that denotes three IR variables at once, and neither a name nor a `select` means them together. Indexing *every* dimension is fine, constant or dynamic |
| a negative select bound (`x[-1]`) | `select`'s bounds are positions in a declared width and the grammar's `value` is unsigned. What is refused is a negative *position*, not a negative index: `reg [1:-10] foo` translates, `foo[-3]` being position 7 |

### Names

| shape | why |
|---|---|
| two declarations mangling to one flat name | a name collision is invisible in structurally valid IR. The reachable shape is a **named statement block**, the one source scope contributing no segment; cross-kind collisions (an instance `f` beside a function `f`) are illegal per §3.13(e), which slang does not enforce |
| a negative genvar in a generate loop, and a negative-indexed unpacked array or memory | the element is named `<base>.<idx>`, so a negative index would spell `blk.-1`, which the grammar's `id` cannot parse |
| an internal symbol reachable through more than one port entry — old-style bit-slice port lists (`m(x[7:4], x[3:0])`), repeated port names (`id(a, a)`) | no single connection names the whole signal, so resolving a reference to it would pick one slice arbitrarily |

### Expressions

| shape | why |
|---|---|
| a value-returning system function in expression position (`$signed`, `$bits`, `$fopen`, seeded `$random(seed)`, …) | rejected by `call.type->isVoid()` rather than a name list, so they all get the same honest reason. Three exceptions below |
| a PASS/FAIL `$display` banner chosen by a conditional (`$display("%s", c ? "PASSED" : "FAIL")`) | the verdict is a *value* `c` selects, not a branch the IR's `if` can guard. Emitting `( noop )` would make the file silently unfalsifiable |
| operators that would emit raw slang enum names: implication, wildcard equality, pattern-`?:`, increment/decrement | — |
| a signed exponent to `**` whose sign bit is not provably clear | §11.4.10 Table 11-4 gives a negative exponent its own answers — 0 for every base but ±1, x for a base of 0 — and neither the head nor the IR's unsigned words say any of that |
| a non-constant declaration initializer (`reg r = c;`) | the paper fixes `σ₀(v) = e` only for constant `e`; LRM 10.5 runs a non-constant one before any procedure starts, which the IR has no form for. Dropping it silently started the variable at x and verified the wrong initial state |
| a context-determined width extension the lowering cannot reach | §11.6.1 lets the context widen an operand past its written width; the IR gives an expression its width bottom-up. Where materializing the widening does not close the gap — the operand's own emission already narrower than the type measured against — it is refused |
| a sign-extending width conversion at an **output port** | §11.8.2 fills with the sign bit and §11.8.4 with x or z, but the port boundary holds no expression in the IR: what it holds is whatever writes the port anywhere in the instance body, including partial writes that must not be extended |
| a `casez` item expression that is not an elaboration-time constant | `casez` treats only `z` as a don't-care, so the don't-care set must be knowable at translation time, and the merge of x and z makes a runtime `z` and a runtime `x` the same value. `casex` has no such restriction — its don't-care set *is* the merged unknown |

The three exceptions to the system-function refusal: bare **`$random`** (no
seed) lowers to `( call random )`, a per-call-site free ghost input; **any call
slang's evaluator resolves at elaboration** is emitted as the constant; and
**`$signed`/`$unsigned` where the cast is provably inert** is dropped and its
operand emitted directly. Void system tasks are not calls either — `$finish` is
`( finish )`, the global halt, and `$display`/`$monitor` become `( noop )` or a
PASS/FAIL `( assert )`.

The width extension is *materialized* rather than refused wherever it can be,
as `( concat <W-w>'b0…0 <operand> )`. Which operators need it:

| operator | widening observable? |
|---|---|
| `+ - * << <<<`, unary `-` | yes — carry, product, shifted-in and borrow bits are kept |
| `~`, `~^` | yes — complementing the extension turns its zeros into ones |
| `/ %` | refused: signedness is exactly what makes it not a no-op |
| `& \| ^` | no — zero-extend both, truncate the result, every bit unchanged |
| `>> >>>` | no — a right shift only moves the extension's zeros down |
| relationals, `== === !== <` … | no — operands are context-determined among themselves; the result is 1 bit |
| `&& \|\|`, reductions, `!` | no — operand self-determined (§11.6.4) |
| `?:`, `select`, `concat`, `{N{…}}` | no — selecting or slicing commutes with the extension |

### Loops

| shape | error |
|---|---|
| a reference to a folded loop variable from outside every loop over it | `loop variable referenced outside the loop` |
| a write to the loop variable in the body | `assignment to the loop variable in the loop body` |
| a nested loop over the same variable | `loop variable also drives a nested loop` |
| a `repeat` count that is not an elaboration-time integer | `repeat count is not a constant integer` |
| a step assigning something other than the loop variable | `loop step does not name the loop variable` |
| a bound whose left operand is not the loop variable (`j < 3`, and the mirrored `3 > i`) | `loop bound does not name the loop variable` |
| a header that evaluates and still has no finite unrolling (`for (i = 0; i < 10; i = i - 1)`, or a step wrapping the variable's width onto its own start) | `invalid loop: trip count exceeds 65536 iterations` |
| a `@(*)` whose read set mentions a folded loop variable | `@(*) read set depends on an unrolled loop variable` |

A canonical `for` is unrolled at translation time and the loop variable folded
into each iteration, so the IR holds **no assignment to it at all** — faithful
only while every reference to it is folded too, which is what the first three
rows check, over the whole design, since a module-level loop variable can be
read hierarchically. Two loops over one `i` in sequence stay accepted.

The legs are `eval()`ed with the loop variable bound to what the previous
iteration left, so the fold is the source's own arithmetic, widths and
signedness. A leg that fails to evaluate is not a refusal — that is the run-time
loop, and it takes the bounded unrolling above. Truncating at the cap would emit
a loop that silently runs fewer iterations than the source says.

The two structural header requirements are refusals rather than bounded
unrollings because they are the shapes where the source is almost certainly not
the loop it looks like. What the step assigns is not checked at all
(`a = (a << 1) | 1` never mentions the variable at the top of its right-hand
side): a step that does not advance the variable is caught by the trip-count cap
directly.

### Subroutine calls

Functions and tasks are both inlined into a single module-level frame, which is
what makes each of these a refusal rather than an approximation:

| shape | why |
|---|---|
| a call to a subroutine declared outside every instance (a package, the compilation unit) | the frame's scope is an instance path and a package has none. A call to another *instance*'s subroutine is supported |
| a `ref` argument | `ref` is an alias, not copy-in/copy-out: the caller sees the body's writes as they happen, and a frame is a copy |
| `return` inside a task with an output or inout argument | an inlined `return` does not cut off what follows it, and LRM 13.5.1 copy-out then writes the caller's variable after the statements the return should have skipped |
| a timing control inside an automatic task | one shared frame is what a *static* task has anyway, but an automatic one gets a fresh frame per invocation, and two invocations overlap exactly when the body can block |

## Multi-driver net resolution

Not a refusal. A `wire`, `wand` or `wor` with several drivers is lowered by
renaming each driver's target to a ghost `<net>._d<k>` and synthesising one
`assign` over the `( resolve … )` head:

```
( block 0 ( assign top.w._d0 top.a ) )
( block 1 ( assign top.w._d1 top.b ) )
( block 2 ( assign top.w ( resolve wire top.w._d0 top.w._d1 ) ) )
```

The head names the net kind and nothing else. Every one of LRM 6.6's tables
distinguishes x from z, and whether the model does is `vs_bmc --split-xz`, so
the tables are the encoder's and the translator has no coarsening of its own to
record: under the split the answers are 6.6 exactly, `z` yielding to a driven
value included; under the merge they are the same tables with `z` read as `x`.

Ghosts are declared at the net's full width, so a ranged driver keeps its select
on its own term. Where a driver is *registered* follows the port's internal
symbol: for a **net** port, each continuous assign inside the instance registers
itself; for a **variable** port, the connection is the driver, because a reg's
writers are not net drivers.

## Lowered rather than refused

- **Non-constant `**`** is an IR head. It is the one head the translator could
  not have lowered itself: square-and-multiply mentions its accumulator twice
  per stage, so as a tree it costs 2^`width(exponent)` multiplications — ~4·10⁹
  nodes for a 32-bit exponent. The encoder has `SharedDefines` and unrolls it in
  `width(exponent)` stages. §11.4.10 makes the exponent self-determined, so `**`
  takes its *left* operand's width and each stage truncates to it.
- **Signed operands to a magnitude-sensitive operator** are carried by seven
  signed heads, `/s %s >=s >s <=s <s >>s`. Under unsigned words such an operator
  would compute the other answer (`-1 >= 1` becoming `255 >= 1`); per §11.8.1
  signedness is a property of the *operation*, decided by both operand types,
  which is what a head can carry and a declaration cannot. `s >= u` stays
  unsigned, and `>>>` still reads only its left operand's signedness.

## Accepted gaps

- Early `return` inside an inlined function does not cut off the trailing
  inlined statements. The task counterpart is a refusal wherever copy-out could
  observe it.
- Same-named locals in *sibling* `begin`/`end` blocks of one subroutine collide.
- Two independent calls of the same function in one statement throw: there is a
  single return variable per function. Two calls of one *task* cannot form this
  shape — a task call is a whole statement, so the first copies out before the
  second copies in.
- A subroutine body is only translated where it is *called*, so an uncalled
  function or task is never refused however far outside the subset it is.
- Net multi-driver detection is per flat name, so it under-reports through port
  chains — never over-reports, which is the direction that matters.

## Accepted, despite looking suspicious

- A block may combine an event control with a delay
  (`always @(posedge clk) begin #1; … end`), nesting as
  `( event ( clk ) ( delay 1 … ) )`.
- An `always` block may **mix `=` and `<=`**, and may assign nothing at all. The
  IR block kind is the *declared* procedure kind, never inferred from the
  assignment operators, so `always` stays `( always … )` and is never promoted
  to `always_comb`/`always_ff`. The three kinds are one SOS rule downstream and
  the kind only tells the BMC how to pick the initial state, so promoting would
  silently change the verdict for a design that said `always` on purpose.
- **The unbased unsized literals `'0 '1 'x 'z`** become sized: §5.7.1 gives them
  the width of their context and replicates the bit across it, so `'1` into a
  4-bit target is `4'b1111`. A context wider than 128 bits is the one shape
  still refused, where slang's own `toString` falls back to decimal.
- **`casez` with a constant item**, lowering to `( === ( & sel MASK ) MASKED )`
  with a `0` at each `z`/`?` bit. An `x` in the item is not masked — casez
  compares it, and `===` compares both rails. It diverges in exactly one place:
  a genuine `z` in the *selector* at a compared bit position, which real casez
  ignores and the merge has already made an `x`. Plain `case` has always
  inherited the same merge.
- **`casex` is exact.** Its don't-care set is x *and* z, precisely the merged
  unknown, and that predicate is observable in the IR as
  `( !== ( u| ( ^ sel item ) ) 1'b1 )` — true iff no bit position has a *known*
  mismatch. Unusually, it is the more faithfully translatable of the two
  wildcard forms.
