# Disagreements — `SUITE=chen`

Counts and rates: `SUITE=chen ../compare/summary.sh`. The files behind them:
`awk -F'\t' '$2 ~ /^MISMATCH/ {print $1, $2}' reference/<arm>.tsv`. This file is
only the causes.

**824** files: Chen et al.'s own edit of the Icarus suite, scored against its
own verdicts.

| cause | files | arms |
|---|---|---|
| zero-delays impose the correct order | `br1000.v` | all four |
| forcing case equality | `casez3.10C/D/E` | all four |
| inlining — a `function`'s locals are shared state, `pr2909555.v` interleaving two calls to one | `function3.11D.v`, `function_exp.v`, `pr2885048.v`, `pr2890322.v`, `pr2909555.v` | `preemptive` only |
| cooperative scheduling avoids a data race | `sched2.v` | the three `--simulator-order` arms |
| `z` vs `x`: a `reg` driving an output port takes the parent net's `z` as σ₀, not its own `x`; the `x`→`0` negedge at t = 0 compares it with an `x` | `memidx.v` | the three `--simulator-order` arms |
| `always @*` read as `always_comb` by us, not by this baseline | `pr2986528.v` | `loow`, `loow-det` |

All but the `inlining` and `z` vs `x` rows are `MISMATCH-PASS` — we pass where
the baseline fails.

The four rates sit within 0.8 pp, where `loow/`'s span 91.4–99.1 %: this
baseline inserts `#0` into 104 of the shared files, which pins the schedule the
arms otherwise disagree about. Causes in depth: [`../loow/MISMATCH.md`](../loow/MISMATCH.md).
