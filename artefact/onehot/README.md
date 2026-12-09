# Case study: choosing the atomicity grain

```sh
./run.sh          # 3 rows, well under a minute
```

One design, one property, three scheduling regimes:

> Between the two extremes there is a grain that proves the property, and it is
> much weaker than either. Which grain that is, is a property of the design.

## The three rows

`run.sh` prints them: scenario, atomic sets, verdict, witness depth, one `ok`
each. Row 1 is fully preemptive and **VIOLATED**; row 2 grants `( atomic 0 2 3
4 )` and **HOLDS**; row 3 is fully cooperative and **HOLDS**.

Row 1 is the standard read pedantically (Chen et al.); row 3 is Lööw, and what
a simulator that runs a process to suspension assumes. Row 2 is the proposal:
statements 1–3, the three reads of the asynchronous select, execute without
preemption — and *nothing else in the design is atomic*. It is the weakest of
the three restrictions that proves the property, so it subsumes row 3:
coarsening a partition only removes behaviours.

Rows 2 and 3 are bounded proofs, and a bounded proof alone proves nothing. What
makes them non-vacuous is row 1 — the same design at a finer grain, with a
counterexample deeper than either witness — together with `assert reached` in
the `progress:` line, which the script reads and fails a HOLDS without. Never
read `time advanced` for this: it is a much weaker claim.

## The design

`dec_temps.sv` is the paper's running example transcribed whole, both blocks,
so nothing is spliced into it. `(s1,s0)` is an asynchronous select in front of
a shared bus; there is no downstream arbiter because the decoder is supposed to
*be* the guarantee. The property is that exactly one lane register is high.

The decode goes through a stage of temporaries, which is why one atomic set of
three statements is enough:

| statements | IR positions | reads | exposure |
|---|---|---|---|
| `ta,tb,tc <= …` | 2–4 | the select, three separate times | can be torn by the environment |
| `qa..qd <= …` | 5–8 | `ta,tb,tc` | none — registers cannot move mid-body |

Position 1 is the event control. NBA commits are eligible only at quiescence
(`sched = nba -> !any_ready`, the paper's (NBA) premise), so a half-run process
is `ready` and nothing can commit underneath it. Tearing the register stage is
therefore harmless, and only the sampling stage needs protecting. A decoder
with no such stage — every statement reading the select directly — is repaired
by no partition at all, only by taking the whole body as one transition.

## The three inputs

The measured path has no translator in it. `dec_temps.{preemptive,sample,cooperative}.vs`
are checked in and are byte-identical apart from their `( atomic … )`
trailers, so a row re-opens with one command:

```sh
BMC_K=48 ../bin/vs_bmc < dec_temps.sample.vs
```

`sv2vs` emits only the two extremes (no trailer, or `--simulator-order`);
nothing in between is produced by any translator, because `Atomic_l` is a set
the *semantics* adds to a design. `run.sh` uses `sv2vs` only for provenance: it
re-derives the two extremes from `dec_temps.sv` and diffs them, and checks that
`dec_temps.sample.vs` is `dec_temps.preemptive.vs` plus exactly the one granted
set. No translator ⇒ that check is skipped with a warning and the three runs
still go. `vs_check` and the encoder's atomic-set validation (consecutive,
disjoint, in range, acyclic) run on every row regardless.

Everything a run generates is kept in `../results/onehot/`: the verdict text,
the derived IR and its diffs.

## The bound

`k = 48`, roughly twice the deepest counterexample (21), so the VIOLATED row is
decided rather than truncated and both HOLDS rows survive well past the depth
at which the finest grain fails. Hand-checked deeper: both still HOLD at
`k = 64` (22 s and 2 s). Bounds are micro-steps — `clk` is a free input, so a
posedge costs no time step.

## Grammar conformance

`dec_temps.sv` is an instance of the paper's `top` grammar:

| production | how the design uses it |
|---|---|
| `top ::= assgn \| block \| decl` | one flat module; no instantiation reaches the translator |
| `decl ::= logic v [= e]` | every variable a scalar `logic` with a constant initialiser |
| `block ::= l: always S` | two blocks: decoder and monitor |
| `S ::= v <= e \| @(ee) S \| assert(e) \| S;S` | exactly these four; no blocking assignment, no `if`, no `#d` |
| `ee ::= posedge e \| ee or ee \| e` | `@(posedge clk)`, `@(qa or …)` |
| `e ::= v \| ¬e \| e∧e \| e∨e \| e⊕e` | `!`, `&&`, `\|\|` on scalars |

Two things the printed grammar does not literally contain:

| used | gap |
|---|---|
| `1'b0`, `1'b1` | `e` has no constants, yet `decl` needs them |
| `===` | makes the decoder total: with `𝔹 = {1,0,x}`, `¬ ∧ ∨ ⊕` alone cannot mask an `x`. The selects are free inputs, unconstrained in every transition, so each may be x; a decoder built from `&&`/`!` alone would emit x lanes and fail in *every* grain, on an artifact rather than on the race |

## Mapping to the paper

The paper's case-study table is one column per scenario, in the order of the
rows above.

| # | `run.sh` | paper column | paper's `Steps` |
|---|---|---|---|
| 1 | `preemptive` | **Preemptive** | 21 — the counterexample |
| 2 | `sample` | **Atomic t•** | `k` — the bound, not the witness (17) |
| 3 | `cooperative` | **Cooperative** | `k` — the bound, not the witness (7) |

The paper's "lines 6-8" are the figure's `ta,tb,tc <= …`, IR positions 2–4.

Verdicts, steps and witnesses reproduce. The `Runtime` row does not: it is
machine-dependent, and two runs here give 0 s, 8–9 s, 1 s against the paper's
1 s, ~13 s, ~3 s.
