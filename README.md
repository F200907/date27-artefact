# verysmol

Bounded model checking for a scheduling semantics of Verilog.

```
design.sv --[ sv2vs ]--> VS IR --[ vs_check ]--> --[ vs_bmc ]--> nuXmv verdict
             translate           well-formedness      encode     HOLDS / VIOLATED
```

| | |
|---|---|
| `sv2vs/` | C++23, on the [slang](https://github.com/MikePopoloski/slang) frontend. SystemVerilog → the VS s-expression IR. Refuses rather than approximates: `sv2vs/docs/unsupported.md` |
| `bmc_nuxmv/` | Rust. Parses the IR (pest) and encodes it for nuXmv 2.2.0 via the queueless transition. Ships `vs_check` and `vs_bmc` |
| `artefact/` | The case study and the four-arm comparison against Lööw's verdicts on the 817-file Icarus suite |

The IR contract between the two tools is `bmc_nuxmv/src/grammar.pest`.

## Build

| | |
|---|---|
| C++23 compiler | tested with GCC 15.3 |
| CMake | ≥ 3.20; tested with 4.3 |
| Rust | edition 2024, so ≥ 1.85; tested with 1.98 |
| Python 3 | the `lint` layer only |
| nuXmv 2.2.0 | separate download (`nuxmv.fbk.eu`), own licence, not shipped. Capital X: `which nuXmv` must succeed |

```sh
(cd sv2vs     && ./scripts/cmake.sh && ./scripts/compile.sh)   # fetches and builds slang; needs network
(cd bmc_nuxmv && cargo build --release)
```

## Test

```sh
(cd sv2vs     && ./scripts/test.sh gate)   # unit + golden + reject
(cd sv2vs     && ./scripts/test.sh unit)   # the ~1 s edit loop
(cd bmc_nuxmv && cargo test)
```

The corpus layers (`lint`, `testcases`, `realworld`) need a corpus linked in;
`artefact/loow/corpus` is one. Layer semantics, baselines and how to write a
test: `sv2vs/docs/testing.md`.

## Run the artefact

```sh
(cd artefact && ./setup.sh && ./run-all.sh)
```

`artefact/README.md` is the reference: the two components, every knob, and how
to re-open a single row.

