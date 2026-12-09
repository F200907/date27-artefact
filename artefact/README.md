# Artefact: bounded model checking for a scheduling semantics of Verilog

Two components: the **case study** (one design, one property, three scheduling
regimes) and the **comparison** (four semantics arms scored against Lööw's
verdicts on the 817-file Icarus Verilog suite).

## Setup

Build `sv2vs`, `vs_check` and `vs_bmc` as the [root README](../README.md)
describes, and have nuXmv 2.2.0 on `$PATH`. Then:

```sh
./setup.sh      # symlinks all four into bin/; prints what it resolved
./setup.sh /path/to/{sv2vs,vs_check,vs_bmc} [nuXmv]   # if not in a sibling tree
```

## Everything, one command

```sh
./run-all.sh          # both components, 100-file sample
./run-all.sh full     # both components, all 817 files
```

Exit status is the verdict: non-zero if any row disagreed with what is checked
in.

## Component 1: the case study

```sh
./onehot/run.sh       # 3 rows, all `ok`
```

The paper's running example at `k = 48`: **VIOLATED** fully preemptive,
**HOLDS** under one atomic set over the three reads of the asynchronous select
(`( atomic 0 2 3 4 )`, the proposal), **HOLDS** fully cooperative. The middle
row is the weakest of the three restrictions that proves the property, and the
first is what makes the two bounded proofs non-vacuous. Its three inputs are
checked-in `.vs` files differing only in that trailer, so nothing is translated
on the measured path. [`onehot/README.md`](onehot/README.md).

## Component 2: the comparison

What the four arms are (`arms.sh` is the definition):

| arm | scheduling | `always @(*)` |
|---|---|---|
| `preemptive` | free, every position its own transition | event control (§9.2.2.2.2) |
| `cooperative` | free, whole process body one transition | event control |
| `loow` | free, cooperative | `always_comb`, triggers last |
| `loow-det` | source order, cooperative | `always_comb`, triggers last |

Agreement rises 91.4 → 99.1 % across that order, but `loow-det` buys its last
disagreements by taking on five of the opposite kind. `summary.sh` prints the
counts; [`loow/MISMATCH.md`](loow/MISMATCH.md) reads them.

```sh
./compare/summary.sh                   # the four columns, from checked-in rows; instant
./compare/summary.sh ic3               # the same, without a bound; instant
./compare/run.sh loow                  # one arm, 100-file sample, ~1 min
./compare/run.sh loow full             # one arm, all 817 files: rates and disagreements
./compare/run.sh loow full && ./compare/ic3.sh loow    # every undecided row again, unbounded
```

The two `summary.sh` forms need no run — they read `loow/reference/`. A sample
run prints no rates (the sample over-weights the mismatch classes) and checks
every row against `loow/reference/<arm>.tsv` instead.

Counts move with machine load (`TIMEOUT`/`MEM-OUT`); rates do not. Every arm
also carries `vs_bmc --split-xz --relative` — fidelity, not one of the four
choices. Causes for every disagreement, the unbounded re-query, and what those
two flags bought: [`loow/MISMATCH.md`](loow/MISMATCH.md).

Each script's own header is its reference — including every knob (`JOBS`,
`K_LADDER`, `BMC_TIMEOUT`, `VM_LIMIT_GB`, `TAG`) and its default. `run.sh` and
`ic3.sh` print the outcome glossary at the end of every run.

### Another suite: `SUITE=<dir>`

A bare name (a directory beside `compare/`) or a path, absolute or relative to
here; `loow` is the default. Nothing validates it — a suite that does not
conform fails at the script that reads the missing file.

| `<suite>/` | |
|---|---|
| `corpus/` | the `.v` files, plus `spec/` for `make-expected.sh` |
| `expected.tsv` | `file expected category source`; the baseline |
| `reference/<arm>.tsv`, `<arm>-ic3.tsv` | what a run is diffed against |
| `quick.list` | optional; without it only `full` and an explicit list run |
| `<name>-output/lv.out` | captured simulator output, for `make-expected.sh` |

`reference/<arm>.tsv` is wider than `full`'s list: it adds the `no-result` files
the baseline reached no verdict for, which enter no rate and which a full run
leaves alone. `summary.sh` splits them off the scored population and prints them
under their own heading, so `TOTAL` is the baseline's result count. Regenerate
those separately — `run.sh` exits 1, since no agreement is *possible*:

```sh
TAG=<arm>-noresult SKIP_COMPARE=1 ./compare/run.sh <arm> ../<suite>/no-result.list
OUT=../results/<suite>/<arm>-noresult-ic3.tsv \
    ./compare/ic3.sh <arm> ../results/<suite>/<arm>-noresult.tsv
```

### Re-opening a row

Every run keeps its evidence in `results/<suite>/<arm>-<list>/`: the `.vs` nuXmv
was asked about, the deciding `vs_bmc` output as `.out`, a refusal's stderr as
`.err`, an `--ic3` transcript as `.ic3`.

```sh
cd results/loow/loow-full
tail -20 con_tri.v.out                                # the counterexample states
BMC_K=20 ../../../bin/vs_bmc --split-xz < con_tri.v.vs   # re-run it
```

**The two `ms` columns are not comparable**, and neither is a mean-able
population: `<arm>.tsv` times the whole file including translation and every
ladder rung, `<arm>-ic3.tsv` brackets one `vs_bmc --ic3` call. On censored rows
(`TIMEOUT`, `MEM-OUT`, `NO-ANSWER`) the figure is the budget, not a cost — split
on the outcome column before totalling anything.

## Layout

```
setup.sh        symlink the executables into bin/
run-all.sh      both components
lib/tools.sh    how every script finds the executables
onehot/         the case study: dec_temps.sv, its three dec_temps.*.vs inputs
                (checked in rather than translated), and run.sh
compare/        every script, one copy for all suites: arms.sh, suite.sh,
                run.sh, one.sh, ic3.sh, summary.sh, make-expected.sh
loow/           the default suite (1111 .v, 817 run); shape as above, plus
                MISMATCH.md, which accounts for every disagreement
chen/           a second simulator, same shape (1112 .v, 824 run). SUITE=chen
results/        everything a run generates -- wiped and rewritten per run
```

`results/` is the only directory written to; removing it resets the artefact.

## Provenance

| | |
|---|---|
| `loow/corpus/` | Icarus regression suite as redistributed in Lööw's artefact, 1111 `.v`: the 817 scored (`spec/used`), the 6 `no-result` that complete its 823 test cases, and 288 never run (`spec/skip`); upstream licence |
| `loow/expected.tsv` | that semantics' own recorded verdict per file — what the comparison scores against. `compare/make-expected.sh` regenerates it from `loow/loow-output/`; no row is hand-written |
| `chen/corpus/`, `chen/expected.tsv` | the same two from Chen et al.'s artefact — its own edit of the Icarus suite (104 of the 817 shared files carry inserted `#0`) and its own verdicts, 809 PASS / 12 FAIL / 3 exception. `SUITE=chen compare/make-expected.sh` regenerates the second |
