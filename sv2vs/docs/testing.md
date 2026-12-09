# The test layers

## One entry point: `scripts/test.sh`

It reimplements no test logic: it orchestrates the per-layer scripts
(`unit.sh`, `regression_*.sh`), each still runnable on its own, and prints one
per-layer verdict plus an overall exit code. Layers come in two kinds:

- gate, binary pass/fail; a failure sets the exit code to 1.
  `unit`, `golden`, `reject`. These must be green on a clean tree.
- report, a count-based corpus run: `lint`, `testcases`, `realworld`. `test.sh`
  prints the count to compare by eye, but the layer never fails the run by
  itself — a non-zero failure count is the expected state, not a regression an
  exit code can judge.

Groups you can pass instead of layer names: `fast` (=unit), `gate`
(unit+golden+reject), `corpus` (lint+testcases+realworld),
`all` (the default).

A note on `golden`: it has two layers. Layer 1 exact-diffs the curated
`golden/*.sv` against blessed `*.vs`, a true gate, always clean. Layer 2 runs
the IR of *every* passing translation through the `vs_check` grammar checker;
that has the **same baseline** as the lint layer, so by default it is
**reported, not fatal**, set `GRAMMAR_STRICT=1` to make any UNPARSEABLE file
fail the exit code again (do this once the baseline is zero). The
name-filtered edit loop (`./scripts/unit.sh [-v] [filter]`) is only available
by calling `unit.sh` directly; `test.sh` takes layer/group names, not a unit
filter.

## Baselines

`./scripts/test.sh` prints them; a baseline is what it says on a clean tree, not
a number copied here. Two that are not obvious from the output:

- The gate layers are clean by definition — any failure is a regression. The
  report layers are not: `lint` must stay at **0** structurally invalid
  translations, but `testcases` has a large expected failure count, since a
  refusal is the designed behaviour for anything outside the subset.
- No corpus ships. `ln -s ../artefact/loow/corpus testcases` is one; without a
  corpus the report layers report nothing and the grammar check falls back to
  the 12 `golden/*.sv`. `regression_lint.sh` globs `$TESTS/*.v` without
  recursing, so a corpus with subdirectories is only partly covered.

**Before quoting any coverage figure**, read `docs/unsupported.md`'s first
section. Bounded unrolling is the translator's one approximation — everything
else in this pipeline throws rather than approximate — so a file that
translates only because a run-time `for` was unrolled to 16 guarded copies is
counted differently from the rest.

### Reading a failure count

A climb is usually honesty, not regression: a stricter check surfaces files that
were only "passing" because a defect went undetected. Several such files were
measured by `artefact/loow/` as returning a *wrong verdict* under a translation
that reported success.

- **Diff the pass sets, not the summary counts.** A climb and a fall in the same
  run cancel; only the two file lists say what actually moved.
- **A file is only ever categorised by the error it reaches**, so lifting one
  limitation delivers fewer files than its category counted — the rest stop one
  construct later. Read a per-category count as an upper bound.
- Every corpus script reads *exit 0 with empty stderr* as its pass criterion,
  and so does `tests/e2e.rs`'s `translate`. A diagnostic describing a **handled**
  condition must therefore be `LOG(Verbose)`, not `LOG(Warn)`: left on stderr it
  counts every file that hits it as a failure.


## Why the corpus scripts are not enough

`regression_iverilog.sh` and friends take minutes and only look at the **exit
code**, so a bug that emits confident nonsense passes them. Every
mistranslation found so far, `( block N` with no kind, unbalanced hoisting
parens, slang enum names as operators, names in no trailer, was invisible to
them. Hence the fast layer:

| Tool | Cost | What it checks |
|---|---|---|
| `scripts/unit.sh [-v] [filter]` | **~0.8 s** | one micro-program per file in `tests/`, one property each |
| `scripts/vs_lint.py FILE\|-` | instant | structural validity of one IR output |
| `scripts/regression_lint.sh` | ~22 s | lint over *every* passing corpus translation; the error channel must stay empty — an `error[...]` finding is a mistranslation, not a style note |

## Writing a test

Each `tests/<area>_<what>.sv` carries its expectations in its **leading comment
block** (parsing stops at the first non-comment line):

- `// assert:` / `// deny:`, substrings of the whitespace-squeezed output
- `// expect:`, must be *rejected*, with this reason (same spelling as
  `reject/*.v`)
- `// xfail: <why>`, known bug: expected to fail, and reports
  **XPASS** if it starts passing
- `// flags: <flags>`, extra CLI flags (e.g. `--simulator-order`, `--loops`),
  spliced in before the filename. The same directive and the same
  leading-comment-only rule are shared by `scripts/regression_golden.sh`'s
  `golden/*.sv` reader, so a blessed `.vs` and the file it is compared against
  are always produced by the same invocation.
- `// warn:`, must translate successfully and emit this substring on
  stderr. Without it a clean translation must be *silent*: any stderr at all
  fails the test, so a new diagnostic can never appear unannounced. Only
  `--loops`' zero-delay-spin warning uses it today
  (`tests/loop_native_zero_delay_spin.sv`); every other `LOG(Warn)` in the
  tool is followed by a throw, and so is an `// expect:` test.

Every non-`expect:` test must also translate cleanly and pass `vs_lint.py`, so
each one doubles as a structural check. Add a test whenever you fix a bug.

## Reading `vs_lint.py` output

It prints a stable rule id per finding (`path:line: error[undeclared-name]: ...`)
so tooling counts ids rather than pattern-matching English. Three channels:

- error, unbalanced/empty forms, a block with no kind, an unknown head in
  operator position (the raw-slang-enum detector: `( LogicalImplication a b )`
  looks like a name anywhere else), malformed literals, wrong arity, duplicate
  labels, and **a name referenced but never declared**, the flat-namespace
  invariant, and by far the most productive rule. Only these set the exit code.
- contract (`--contract`), well-formed IR that `grammar.pest` does not yet
  accept, parked here until the rule lands. **Empty**: the forms that used to
  live here — `( event ... )`, the `u&`/`u|`/`u^` reductions, dynamic `select`
  bounds — are first-class in the grammar, in `vs_check`, and in the accepted
  sets here. The channel and flag remain, ready to re-park any future emitter
  shape the grammar has not caught up to.
- question, an open design question, once per file. **Empty**: `scalar-width-0`
  was its only entry and is decided (see below). The channel remains, for the
  next question worth surfacing once per file rather than per occurrence.

`vs_check` (the Rust binary, `bmc_nuxmv/target/debug/vs_check`) owns **grammar
conformance**, `regression_golden.sh` layer 2 runs the IR of every passing
translation through it. `vs_lint.py`'s grammar-shaped tables duplicate the
grammar only as a fast interim check; `vs_lint.py` permanently owns the
**semantic** invariants a pest grammar cannot express, name closure, label
uniqueness, trailer well-formedness. The two checkers agree by construction:
every file `vs_check` calls UNPARSEABLE is also an `error[...]` here (the
negative-literal `-N'sb...`, non-binary `'d`, and `$`/escaped/`<n>` name defects
are all `error[bad-token]`), so `vs_check`'s reject set is a strict subset of
`vs_lint.py`'s error channel.

## `( declared v[N] )` is a bit count, always

`N` is a width in bits with no second meaning, so a scalar declares `[1]`, never
`[0]` as a scalar marker. Nothing downstream ever read `0` as a distinct width
(`word_width` in `src/encode/mod.rs` takes `(*size).max(1)`, and the grammar's
bracketless `scalar` form already means one bit), and the paper's grammar prints
no `declared` form: an IR-contract decision between the two tools only.

