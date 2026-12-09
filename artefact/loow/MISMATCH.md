# Disagreements

Regenerate, do not hand-edit:

```sh
./run.sh <arm> full     # the per-file table, at the end of the run
./summary.sh            # the four columns
./summary.sh ic3        # the unbounded table below
awk -F'\t' '$2 ~ /^MISMATCH/ {print $1, $2}' reference/<arm>.tsv   # one arm's files
```

The verdict column is ours: `MISMATCH-FAIL` is we say FAIL where the baseline
says PASS, `MISMATCH-PASS` the reverse.

**817** files — the ones the baseline collected a result for —
`K_LADDER="10 20 40 80 120 200"`, `BMC_TIMEOUT=45`, `VM_LIMIT_GB=20`, `JOBS=8`.
Rows: `reference/<arm>.tsv`.

`reference/<arm>.tsv` holds 823, the suite's whole test-case set: the six
`no-result` files below are merged into it. `summary.sh` splits them off and
prints them under their own heading, so every count here is over the 817. Only
those 817 are in `run.sh <arm> full`'s list, so a full run diffs against 817 of
the 823 reference rows and leaves the rest alone.

Every arm runs `vs_bmc --split-xz --relative`; neither is one of the four
choices, both are encoder fidelity (`arms.sh`). `--relative` re-based these
columns: it removes the `t <= N` horizon that truncated a repeating `#d` after
one period, so **47 files that previously reached no verdict now do**.

## The four columns

`./summary.sh` prints them. Each step toward the baseline's reading removes
disagreements, but read the two mismatch rows and not the rate: `MISMATCH-FAIL`
falls 42 → 20 → 6 → 0 while `loow-det` buys that last 6 by taking on 5
`MISMATCH-PASS` and losing all 5 `MATCH-FAIL`. The single rate hides that trade;
the counts are the claim.

## Causes

Each file appears in exactly one row.

| cause | files | clears at |
|---|---|---|
| preemption: an `initial` writes a signal and reads it back, so the verdict needs the `always` block to have run to completion in between | `casex3.9A–E`, `casez3.10A/C/D/E`, `contrib8.5.v`, `function3.11D.v`, `function_exp.v`, `idiv1.v`, `mult1.v`, `pr2202846b.v`, `pr2885048.v`, `pr2890322.v`, `sched2.v`, `talu.v`, `varlsfht1.v`, `varrshft1.v`, `wildsense.v` (22) | `cooperative` |
| a `function`'s inlined locals are shared state, and a free `<_σ` interleaves two calls to it | `pr2909555.v` (1) | `cooperative` |
| `always @*` read as `always_comb` by the baseline, not by us (§9.2.2.2.2) | `case3.8A/B/C`, `port-test5/6`, `pr1581580.v`, `pr1694427.v`, `pr2450244.v`, `pr2470181a.v`, `pr2986528.v`, `pr2974216.v`, `pr2974216b.v`, `wildsense2.v` (13), `memidx.v` on `cooperative` only | `loow` |
| `<_σ` free — schedules §4.7 permits and no simulator picks | `always3.1.5A–F` (6) | `loow-det` |
| source order suppresses the racing schedule that reaches the FAILED banner | `br991a.v`, `pr1956211.v`, `pr2470181b.v`, `undefined_shift.v`, `vardly.v` (5) | `MATCH-FAIL` in the other three arms |

`idiv1.v` and `mult1.v` clear at `cooperative` into `TIMEOUT`, not
`MATCH-PASS`; they reach `MATCH-PASS` at `loow-det`. `memidx.v` is
budget-sensitive — it moves between `TIMEOUT`/`VACUOUS`/`MISMATCH-FAIL` with
load, and in this run is a `TIMEOUT` on `preemptive` and a disagreement on
`cooperative`.

`pr2909555.v`: three continuous assigns call one `function`, whose inlined
`Copy`/`Value` are single shared variables; under a free `<_σ` the `res_c` call
writes `Value` between the `res_a` call's write and its read, so `res_a` takes
`c`'s sign-extended `8'hff` where `a` should crop to `8'h01`. A simulator
evaluates each call atomically and never sees it.

## What `--split-xz` removed

On by default in every arm (`arms.sh`). Three files that were disagreements
under the merge are agreements under the split, at no measurable cost — 4.9 s
against 5.3 s over the corpus's x/z-sensitive files:

| file | merged | split |
|---|---|---|
| `case3.8D.v` | `MISMATCH-FAIL` | `MATCH-PASS` |
| `undefined_shift.v` | `MISMATCH-PASS` | `MATCH-FAIL` |
| `con_tri.v` | `MISMATCH-FAIL` | `MATCH-PASS` |

`con_tri.v` is the tristate bus, and it moved only once the resolution stopped
being a formula the translator inlined: `z` yielding to a driven value is the
whole of §6.6.1, and no expression over the merged rails can say it. The
`( resolve … )` head defers all three of 6.6's tables to the encoder, where
`XzMode` decides. On the `preemptive` arm the row needs more than the
45 s rung budget and lands in `TIMEOUT`; the correct model is harder to check
than the one that answered `x` unconditionally.

The nine undriven-net files (`br_gh99a/p/q.v`, `pr1474318.v`, `pr1695322.v`,
`pr1776485.v`, `pr2837451.v`, `pr2973532.v`, `uwire.v`) and `extend.v` stay
`MATCH-PASS`: every net's `σ₀` is pinned to all-`z`, which removes the
hazard the split would otherwise have exposed.

## What the driver-registration fix removed

The `( resolve … )` head is only reached if the drivers are *registered*, and
through a port chain they were not: an output port's connection was counted as
the driver, so a net driven from inside two sibling instances registered one
driver at the enclosing level and none at either inner one. Now a **net**
port registers nothing and each continuous assign inside registers itself; a
**variable** port keeps the connection as its driver, because a reg's writers
are not net drivers.

| file | before | after |
|---|---|---|
| `pr2219441b.v` | `MISMATCH-FAIL` — two `assign top.Z` blocks, resolved by neither, so the last writer won | `MATCH-PASS` |
| `br965.v` | `NO-XLATE` — three `inout` ports the instance only *reads*, counted as three drivers overlapping a whole-name one | `MATCH-PASS` |

**The resolution causes are now empty.** Between this and `XzMode`, no arm
disagrees with the simulator over a multiply-driven net; every row in the causes
table above is a scheduling question.

## Unbounded (`./ic3.sh <arm>`)

Every row the bound left undecided, re-asked without one — the `HOLDS` rows and
the `TIMEOUT` rows. `JOBS=8`, `BMC_TIMEOUT=45`. Rows: `reference/<arm>-ic3.tsv`;
`./summary.sh ic3` prints both tables.

### `HOLDS` rows — a bounded pass made unconditional

`PROVED`/`NO-ANSWER` moves by a few rows between runs — a 45 s budget is the
only thing separating them, so it is the same load sensitivity as `TIMEOUT`.
`DEAD-ASSERT` and `VIOLATED` are structural and did not move.

Three facts the bounded columns cannot carry:

- **`VIOLATED` is 0 in all four arms.** IC3 contradicted no bounded `HOLDS`, on
  any arm — an independent check that the ladder's passes are not artefacts of
  the bound.
- **`loow-det`'s 5 `MISMATCH-PASS` rows are all `PROVED`.** `HOLDS` is the
  verdict column, so those rows are in this table too — and IC3 confirms
  unboundedly that our semantics really does pass where Lööw fails. That
  disagreement is a genuine semantic difference, not the ladder stopping short.
- **`DEAD-ASSERT` separates the two kinds of `VACUOUS`.** `param_string.v` and
  `pr1983762.v` in every arm, plus `pr2909555.v` in the three `--simulator-order`
  arms, have an assertion unreachable in *every* reachable state, so no `k` would
  ever have reached it. Each was already `VACUOUS` at the bound — no bounded pass
  is downgraded — and a ladder cannot make that distinction however deep it goes.

94–97 % of bounded passes become unbounded proofs. The remainder is `NO-ANSWER`:
IC3's characteristic failure, since unlike BMC it has no completed smaller bound
to fall back on.

Removing the horizon (`--relative`) **helps** IC3 rather than costing it. Under
absolute time two states differing only in `t` are distinct, so an invariant has
to be re-established at every one of `N` values; countdowns quotient them
together.

### `TIMEOUT` rows — no bounded verdict at all

The ladder reached nothing on these, and BMC failing is no evidence IC3 will:
it does not unroll, so deep-but-narrow is exactly the case that is
hard-to-unroll and easy-to-invariant.

**18 of 158 rows that had no claim now have one, and every one of them is an
agreement.** Scored the way `run.sh` scores — `PROVED` is `HOLDS` + reached, so
it lands in the `MATCH-PASS` cell, and `./summary.sh ic3` prints these rows under
each table. The rates **barely move**: +0.2 pp on `preemptive`, under 0.1 pp on
the other three. That is the result — the `TIMEOUT` population was not hiding
disagreements, and the published rates stand as they are. No
`reference/<arm>.tsv` row is re-blessed from this: the bounded outcome column is
what the ladder said, and this is a separate claim in a separate file.

A `VIOLATED` here would have been a counterexample the ladder never reached — a
finding about corpus depth. There were none.

`preemptive` converts the largest share (18 % against 9 / 9 / 0 %) for the same
reason it times out 2× as often: every position is its own transition, so its
state space is the deepest per source line and the least suited to unrolling.

## The `no-result` files

Six files are in the suite's 823 test cases but the baseline collected no
verdict for them — the gap between `lv.summary`'s "823 test cases" and its "817
results". `expected.tsv` gives them `NONE`/`no-result`, so they can reach no
claim and no rate above includes them. Their rows are merged into
`reference/<arm>.tsv` and `reference/<arm>-ic3.tsv`, which is what makes those
files 823 rows rather than 817; `summary.sh` splits them back out and prints
them under `rows outside Loow's result set`, so no count above carries them.
Only one of the six is `NO-REFERENCE` — the other five are refused earlier, and
blending them adds 3 to `NO-XLATE`, 2 to `ENCODE-LIMIT` and 2 to `preemptive`'s
`TIMEOUT`.

They are not in `run.sh <arm> full`'s list; regenerate them on their own with
the commands in [`../README.md`](../README.md#another-suite-suitedir). `run.sh`
exits 1 on that list — no agreement is *possible*, so its "a run that reproduced
nothing is a failed run" guard fires. That is expected, not a defect.

| file | `preemptive` | the three `--simulator-order` arms |
|---|---|---|
| `pow_reg_signed.v`, `pow_reg_unsigned.v` | `NO-XLATE` — `real` has no IR representation | same |
| `pr2913927.v` | `NO-XLATE` — `disable` | same |
| `br1000.v` | `NO-REFERENCE`: HOLDS, PASSED reached at `k=80` | at `k=20` |
| `pr1696137.v`, `array4.v` | `TIMEOUT` | `ENCODE-LIMIT` |

`br1000.v` is `PROVED` unbounded in all four arms — we answer where the baseline
did not — but the cost gradient is the point: 40 s under `preemptive` against
1.2–2.2 s under whole-body atomicity.

`pr1696137.v` and `array4.v` are the reverse trade, and the sharpest statement
of it in the corpus: whole-body atomicity is cheaper to *solve* but can be
impossible to *build*. `array4.v`'s composed transition spans 458,763 positions
over 131,074 written rails, past `$BMC_MAX_ATOMIC`,
where the same design without `--simulator-order` encodes and merely times out.

## Reading the numbers

- Compare **rates**, never counts. `TIMEOUT`/`MEM-OUT` move with machine load
  and are subtracted from denominators. Across re-runs at different job counts
  the `preemptive` arm has reached 474, 481, 490 and 491 verdicts; the
  agreement rate reads within 0.5 pp the whole way.
- `NO-XLATE` (250) is identical in all four arms: the arm flags are scheduling
  and lowering choices, not subset restrictions.
- `NO-REFERENCE` (3) is not ours at all: `br1001.v`, `pr1777103.v` and
  `pr1913918b.v` are files the baseline's own implementation threw an exception
  on. Two more exception files, `bufif.v` and `gate_connect1.v`, are `NO-XLATE`
  first — the outcome column reports where *our* pipeline stopped, so it is the
  earlier refusal that wins. `NO-REFERENCE` is therefore never the count of
  rows without a baseline verdict: that is 5 here, and 817 − 5 = **812** rows
  carry a `PASS`/`FAIL` to agree with.
- The ladder is what makes `VACUOUS` small. At `k = 20` the `preemptive` arm has
  183 vacuous rows; at `k ≤ 200` it has 7.
