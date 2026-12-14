# Mismatches

This file contains an easier to read version of the mismatches against Chen et al.'s and Lööw's results.

- "zero-delays impose correct order": according to our understanding of the standard, the `#0` present in the benchmark should result in a passing verdict
- "forcing case equality": the tool wrongly maps `z` bits to `x` in `casez` comparisons for the case expressions; the standard assumes a "don't care"
- "inlining": the tool inlines (non-recursive) functions, which introduces additional preemption points; an interpretation of the standard results in functions always executing atomically
  - "shared function locals": several function calls read and write to the same shared variables
- "`z` vs `x` modelling error": the tool merges a register and wire, resulting in wrong initialization
- "`always @*` != `always_comb` semantics": the latter is executed only after all the other processes have started already; `always @*` needs to be scheduled and then wait for any change in its inputs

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

| file              | verdict       | reason                              |
| ----------------- | ------------- | ----------------------------------- |
| `br1000.v`        | MISMATCH-PASS | zero-delays impose correct order    |
| `casez3.10C.v`    | MISMATCH-PASS | forcing case equality               |
| `casez3.10D.v`    | MISMATCH-PASS | forcing case equality               |
| `casez3.10E.v`    | MISMATCH-PASS | forcing case equality               |
| `function3.11D.v` | MISMATCH-FAIL | inlining                            |
| `function_exp.v`  | MISMATCH-FAIL | inlining                            |
| `pr2890322.v`     | MISMATCH-FAIL | inlining                            |
| `pr2885048.v`     | MISMATCH-FAIL | inlining                            |
| `pr2909555.v`     | MISMATCH-FAIL | inlining - shared `function` locals |

## Lööw

The verdict column is ours - `MISMATCH-FAIL` means we say FAIL where Lööw says PASS, and `MISMATCH-PASS` the reverse.

### `loow-det` - 5

| file                | verdict       | reason                             |
| ------------------- | ------------- | ---------------------------------- |
| `br991a.v`          | MISMATCH-PASS | `P2·P1·P2·P1·…` != `P1·P2·P2·P1·…` |
| `pr1956211.v`       | MISMATCH-PASS | known race condition               |
| `pr2470181b.v`      | MISMATCH-PASS | known race condition               |
| `undefined_shift.v` | MISMATCH-PASS | known race condition               |
| `vardly.v`          | MISMATCH-PASS | known race condition               |

### `loow` - 6

| file             | verdict       | reason                                   |
| ---------------- | ------------- | ---------------------------------------- |
| `always3.1.5A.v` | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5B.v` | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5C.v` | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5D.v` | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5E.v` | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5F.v` | MISMATCH-FAIL | passing only if `initial` ordered before |

### `cooperative` - 20

| file             | verdict       | reason                                   |
| ---------------- | ------------- | ---------------------------------------- |
| `always3.1.5A.v` | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5B.v` | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5C.v` | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5D.v` | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5E.v` | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5F.v` | MISMATCH-FAIL | passing only if `initial` ordered before |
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
| `always3.1.5A.v`  | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5B.v`  | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5C.v`  | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5D.v`  | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5E.v`  | MISMATCH-FAIL | passing only if `initial` ordered before |
| `always3.1.5F.v`  | MISMATCH-FAIL | passing only if `initial` ordered before |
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
| `function3.11D.v` | MISMATCH-FAIL | inlining                                 |
| `function_exp.v`  | MISMATCH-FAIL | inlining                                 |
| `idiv1.v`         | MISMATCH-FAIL | preemption of `initial`                  |
| `mult1.v`         | MISMATCH-FAIL | preemption of `initial`                  |
| `pr2202846b.v`    | MISMATCH-FAIL | preemption of `always`                   |
| `pr2885048.v`     | MISMATCH-FAIL | inlining                                 |
| `pr2890322.v`     | MISMATCH-FAIL | inlining                                 |
| `pr2909555.v`     | MISMATCH-FAIL | inlining - shared `function` locals      |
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
