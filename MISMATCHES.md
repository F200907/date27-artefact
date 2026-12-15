# Mismatches

This file contains an easier to read version of the mismatches against Chen et al.'s and Lööw's results. Note that the modes called `loow` and `loow-det` correspond to `Comb` and `Comb+det`.

- "zero-delays impose correct order": according to our understanding of the standard, the `#0` present in the benchmark should result in a passing verdict
- "forcing case equality": Our tool incorrectly interprets `casez` with the same semantics as `casex`. In particular, our tool only matches `z` bits with themselves whereas the standard matches `z` bits with any other bit.
- "inlined preemption points": Our tool inlines (non-recursive) functions, carrying over any existing preemption points. The standard is ambiguous about this, with one possible interpretation treating functions as atomic.
- "inlined shared function locals": multiple function calls may read and write to the same shared variables
- "`z` vs `x` modelling error": the tool merges a register and wire, resulting in wrong initialization
- "`always @*` vs `always_comb` semantics": depending on the preemption model in our tool, `always @*` blocks may be interpreted following both Chen et al. and the standard; or alternatively following Lööw with the same semantics as `always_comb`. Some mismatches are due to different choices in this matter.
- "cooperative avoids data race": failures due to preemption are not possible in cooperative mode.
- "determinism avoids data race": failures due to arbitrary scheduling are not possible in deterministic mode.
- "initial scheduling": failures due to arbitrary prioritization of `initial` blocks.
- "preemption of always": failures due to arbitrary preemption of `always` blocks.

## Chen et al.

The verdict column is ours - `MISMATCH-FAIL` means we say FAIL where Chen et al. says PASS, and `MISMATCH-PASS` the reverse.

### `loow-det` - 7

| file           | verdict       | reason                                 |
| -------------- | ------------- | -------------------------------------- |
| `br1000.v`     | MISMATCH-PASS | zero-delays impose correct order       |
| `casez3.10C.v` | MISMATCH-PASS | forcing case equality                  |
| `casez3.10D.v` | MISMATCH-PASS | forcing case equality                  |
| `casez3.10E.v` | MISMATCH-PASS | forcing case equality                  |
| `memidx.v`     | MISMATCH-FAIL | `z` vs `x` modelling error             |
| `sched2.v`     | MISMATCH-PASS | cooperative avoids data race           |
| `pr2986528.v`  | MISMATCH-PASS | `always @*` != `always_comb` semantics |

### `loow` - 7

| file           | verdict       | reason                                 |
| -------------- | ------------- | -------------------------------------- |
| `br1000.v`     | MISMATCH-PASS | zero-delays impose correct order       |
| `casez3.10C.v` | MISMATCH-PASS | forcing case equality                  |
| `casez3.10D.v` | MISMATCH-PASS | forcing case equality                  |
| `casez3.10E.v` | MISMATCH-PASS | forcing case equality                  |
| `sched2.v`     | MISMATCH-PASS | cooperative avoids data race           |
| `pr2986528.v`  | MISMATCH-PASS | `always @*` != `always_comb` semantics |
| `memidx.v`     | MISMATCH-FAIL | `z` vs `x` modelling error             |

### `cooperative` - 6

| file           | verdict       | reason                           |
| -------------- | ------------- | -------------------------------- |
| `br1000.v`     | MISMATCH-PASS | zero-delays impose correct order |
| `casez3.10C.v` | MISMATCH-PASS | forcing case equality            |
| `casez3.10D.v` | MISMATCH-PASS | forcing case equality            |
| `casez3.10E.v` | MISMATCH-PASS | forcing case equality            |
| `sched2.v`     | MISMATCH-PASS | cooperative avoids data race     |
| `memidx.v`     | MISMATCH-FAIL | `z` vs `x` modelling error       |

### `preemptive` - 9

| file              | verdict       | reason                             |
| ----------------- | ------------- | -----------------------------------|
| `br1000.v`        | MISMATCH-PASS | zero-delays impose correct order   |
| `casez3.10C.v`    | MISMATCH-PASS | forcing case equality              |
| `casez3.10D.v`    | MISMATCH-PASS | forcing case equality              |
| `casez3.10E.v`    | MISMATCH-PASS | forcing case equality              |
| `function3.11D.v` | MISMATCH-FAIL | inlined preemption points          |
| `function_exp.v`  | MISMATCH-FAIL | inlined preemption points          |
| `pr2890322.v`     | MISMATCH-FAIL | inlined preemption points          |
| `pr2885048.v`     | MISMATCH-FAIL | inlined preemption points          |
| `pr2909555.v`     | MISMATCH-FAIL | inlined shared function locals     |

## Lööw

The verdict column is ours - `MISMATCH-FAIL` means we say FAIL where Lööw says PASS, and `MISMATCH-PASS` the reverse.

### `loow-det` - 5

| file                | verdict       | reason                             |
| ------------------- | ------------- | ---------------------------------- |
| `br991a.v`          | MISMATCH-PASS | determinism avoids data race       |
| `pr1956211.v`       | MISMATCH-PASS | determinism avoids data race       |
| `pr2470181b.v`      | MISMATCH-PASS | determinism avoids data race       |
| `undefined_shift.v` | MISMATCH-PASS | determinism avoids data race       |
| `vardly.v`          | MISMATCH-PASS | determinism avoids data race       |

### `loow` - 6

| file             | verdict       | reason                                   |
| ---------------- | ------------- | ---------------------------------------- |
| `always3.1.5A.v` | MISMATCH-FAIL | initial scheduling |
| `always3.1.5B.v` | MISMATCH-FAIL | initial scheduling |
| `always3.1.5C.v` | MISMATCH-FAIL | initial scheduling |
| `always3.1.5D.v` | MISMATCH-FAIL | initial scheduling |
| `always3.1.5E.v` | MISMATCH-FAIL | initial scheduling |
| `always3.1.5F.v` | MISMATCH-FAIL | initial scheduling |

### `cooperative` - 20

| file             | verdict       | reason                                   |
| ---------------- | ------------- | ---------------------------------------- |
| `always3.1.5A.v` | MISMATCH-FAIL | initial scheduling                       |
| `always3.1.5B.v` | MISMATCH-FAIL | initial scheduling                       |
| `always3.1.5C.v` | MISMATCH-FAIL | initial scheduling                       |
| `always3.1.5D.v` | MISMATCH-FAIL | initial scheduling                       |
| `always3.1.5E.v` | MISMATCH-FAIL | initial scheduling                       |
| `always3.1.5F.v` | MISMATCH-FAIL | initial scheduling                       |
| `case3.8A.v`     | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `case3.8B.v`     | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `case3.8C.v`     | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `memidx.v`       | MISMATCH-FAIL | `z` vs `x` modelling error               |
| `port-test5.v`   | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `port-test6.v`   | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `pr1581580.v`    | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `pr1694427.v`    | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `pr2450244.v`    | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `pr2470181a.v`   | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `pr2974216.v`    | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `pr2974216b.v`   | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `pr2986528.v`    | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `wildsense2.v`   | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |

### `preemptive` - 42

| file              | verdict       | reason                                   |
| ----------------- | ------------- | ---------------------------------------- |
| `always3.1.5A.v`  | MISMATCH-FAIL | initial scheduling                       |
| `always3.1.5B.v`  | MISMATCH-FAIL | initial scheduling                       |
| `always3.1.5C.v`  | MISMATCH-FAIL | initial scheduling                       |
| `always3.1.5D.v`  | MISMATCH-FAIL | initial scheduling                       |
| `always3.1.5E.v`  | MISMATCH-FAIL | initial scheduling                       |
| `always3.1.5F.v`  | MISMATCH-FAIL | initial scheduling                       |
| `casex3.9A.v`     | MISMATCH-FAIL | preemption of `always`                   |
| `casex3.9B.v`     | MISMATCH-FAIL | preemption of `always`                   |
| `casex3.9C.v`     | MISMATCH-FAIL | preemption of `always`                   |
| `casex3.9D.v`     | MISMATCH-FAIL | preemption of `always`                   |
| `casex3.9E.v`     | MISMATCH-FAIL | preemption of `always`                   |
| `casez3.10A.v`    | MISMATCH-FAIL | preemption of `always`                   |
| `casez3.10C.v`    | MISMATCH-FAIL | preemption of `always`                   |
| `casez3.10D.v`    | MISMATCH-FAIL | preemption of `always`                   |
| `casez3.10E.v`    | MISMATCH-FAIL | preemption of `always`                   |
| `contrib8.5.v`    | MISMATCH-FAIL | preemption of `always`                   |
| `function3.11D.v` | MISMATCH-FAIL | inlined preemption points                |
| `function_exp.v`  | MISMATCH-FAIL | inlined preemption points                |
| `idiv1.v`         | MISMATCH-FAIL | preemption of `initial`                  |
| `mult1.v`         | MISMATCH-FAIL | preemption of `initial`                  |
| `pr2202846b.v`    | MISMATCH-FAIL | preemption of `always`                   |
| `pr2885048.v`     | MISMATCH-FAIL | inlined preemption points                |
| `pr2890322.v`     | MISMATCH-FAIL | inlined preemption points                |
| `pr2909555.v`     | MISMATCH-FAIL | inlined shared function locals           |
| `sched2.v`        | MISMATCH-FAIL | preemption of `initial`                  |
| `talu.v`          | MISMATCH-FAIL | preemption of `always`                   |
| `varlsfht1.v`     | MISMATCH-FAIL | preemption of `initial`                  |
| `varrshft1.v`     | MISMATCH-FAIL | preemption of `initial`                  |
| `wildsense.v`     | MISMATCH-FAIL | preemption of `always` and `initial`     |
| `case3.8A.v`      | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `case3.8B.v`      | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `case3.8C.v`      | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `port-test5.v`    | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `port-test6.v`    | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `pr1581580.v`     | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `pr1694427.v`     | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `pr2450244.v`     | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `pr2470181a.v`    | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `pr2974216.v`     | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `pr2974216b.v`    | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `pr2986528.v`     | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
| `wildsense2.v`    | MISMATCH-FAIL | `always @*` != `always_comb` semantics   |
