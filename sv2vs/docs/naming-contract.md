# Names in the IR

Everything the IR names is a **flat dotted name**: the hierarchical path,
flattened. This is what you need to read emitted IR; the translator-side
invariants that keep the two ends in sync live with the code.

## How a name is built

`<one segment per enclosing scope><variable>`. Two scope kinds contribute a
segment, and nothing else does:

| scope | segment |
|---|---|
| instance | its name; an instance-array element is `<array>.<idx>`, the index being `range.lower() + arrayPath` |
| instantiated generate block | its LRM §27.4 name — a label, or `genblk<n>` when unnamed — and one iteration of a loop generate is that name indexed by the **genvar value**, `<name>.<idx>` |

Not the LRM's `<name>[<idx>]`: the grammar's `id` has no brackets, and `.` is
the scheme instance arrays and unpacked-array scalarization already use.

A **named statement block** contributes nothing, which is the one shape that
can still collide: `initial begin : b reg x; end` beside
`initial begin : c reg x; end` both spell `a.x`, and sv2vs refuses it.

**What makes the flattening collision-free is the LRM, not this scheme.**
§3.13(e) unifies instance names, functions, tasks, named blocks, nets and
variables into one module name space and forbids redeclaring in it, so a legal
design's hierarchical paths cannot collide. slang does not enforce §3.13 — it
accepts an instance `f` beside a function `f` — so sv2vs does, over one map
covering every declaration kind. A name collision is invisible in structurally
valid IR, which is why it is a refusal and not a repair.

## Subroutine frames

A function's or task's variables are module-level state at
`<scope>.<fn>.<var>`, and a function's return value is `<scope>.<fn>.<fn>`.
An unpacked-array local scalarizes underneath that exactly as a module-level
memory does, `<scope>.<fn>.<var>.<idx>`. `<scope>` is the **declaring** scope on
both sides, so inlining a call also runs the body there: a body reference to a
port resolves through the declaring instance's connections, not the caller's.
Copy-in/copy-out stay in the caller's scope, being reads of the caller's
actuals.

Statics persist across expansions; an `automatic` subroutine x-resets everything
not copied in, which for a task includes its output formals.

## A connected port has no name of its own

A port reference is resolved by emitting the **connection expression** in the
scope it was written in — the instantiation site, one level out. `sub u0(.a(s))`
therefore emits `top.s`, not `top.u0.s`, and multi-level port chains bottom out
at the real declaration. This is derived from the elaborated AST, so a plain
reference and a hierarchical one into an instance answer the same.

The consequence is that the port boundary holds no expression the IR can attach
anything to, which is where several refusals in
[`unsupported.md`](unsupported.md) come from — a port initializer, and a
sign-extending width conversion at an output port.

## Reserved segments

A segment starting with `_` belongs to the translator and can never come from
source, which is what makes a synthesised name collision-free structurally: a
source segment must start with a letter. (It costs one corpus file, `pr842.v`,
whose `_foo` is legal SystemVerilog.) The `<base>.<idx>` of array scalarization
needs no sigil — it starts with a digit, which is forbidden too.

There is one synthesised name: the **driver ghost** `<net>._d<k>`, built when a
multiply-driven net is resolved. Not `<net>$_d<k>`, because `$` is outside the
grammar's `id` and `bmc_nuxmv`'s `mangle` already spells `.` as `$` in SMV, so
`w$_d0` and `w._d0` would land on one SMV variable.

## Worked examples

`golden/hierarchy.sv` and `golden/generate.sv` are the two smoke tests, each
diffed against a blessed `.vs` by `./scripts/regression_golden.sh` — read those
rather than translating by hand.

- `hierarchy.sv`: instance arrays, port slicing, port resolution and
  hierarchical refs at once. A 3-level port chain bottoms out at top and is
  sliced per element, so leaf's block for element 0 reads
  `( select 32'sb0 32'sb0 top.s )`; a hierarchical `m[0].probe` is
  `top.m.0.probe`. Any `top.m.…s`-style name not in the `declared` trailer means
  port resolution broke.
- `generate.sv`: nested named loops, an unnamed conditional, and a module
  instantiated per iteration. Expect `top.outer.<i>.inner.<j>.r` and
  `top.genblk2.s` — and a bare `top.clk` inside those blocks, since `clk` is
  declared outside them.
