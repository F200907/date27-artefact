//! `bmc-nuxmv`: usage banner. The crate's work is done by two binaries;
//! this one only says which.

fn main() {
    println!(
        "\
bmc-nuxmv: VS IR -> nuXmv bounded model checking.

Two binaries do the work; both read VS IR from a file argument or stdin.

  vs_check [file.vs]   grammar + typed-AST conformance check.
                       Exit 0 on success, 1 with the error on stderr;
                       AST-level warnings go to stderr, exit code untouched.

  vs_bmc   [file.vs]   encode to SMV and model check to bound K.
                       Exit 0 HOLDS, 1 counterexample, 2 pipeline error,
                       3 nuXmv timed out (never reported as HOLDS).
                       Env: BMC_K (default 10), BMC_TIMEOUT, BMC_PROGRESS=0.
                       --deterministic  fire ready processes in source order
                       (the paper's `<_sigma`).  A HOLDS then holds for that
                       schedule only; a counterexample is still real.
                       --comb-last  an always_comb takes its time-zero trigger
                       only after every initial/always procedure has started
                       (LRM 9.2.2.2).  Independent of --deterministic.
                       --jump-to-deadline  advance time to the earliest
                       pending deadline instead of tick by tick.  Same
                       reachable states, far less bound, for a design whose
                       stimulus runs to a large `#d`.
                       --fuse-quiescent  let a step that writes no variable
                       and leaves rule NBA the only eligible action commit
                       `y` in the same transition.  One micro-step less per
                       clock edge; a HOLDS is unweakened.
                       --relative  carry deadlines as countdowns and drop
                       absolute time entirely.  No `t` means no time bound and
                       no horizon, so a repeating `always #d` is not truncated
                       after one period; the advance is to the earliest
                       deadline, so it subsumes --jump-to-deadline.
                       --split-xz  keep x and z apart instead of merging
                       them.  Off by default; see notes-x-propagation.
                       --ic3  answer unboundedly with IC3 instead of BMC.
                       BMC_K is then ignored, and so is the progress witness.
                       --emit-smv  print the SMV model this run would check
                       to stdout and stop, without invoking nuXmv.  Honours
                       the flags above; the engine and the bound are command
                       -file lines, so --ic3 and BMC_K do not appear in it.

  cargo run --bin vs_check -- file.vs
  cargo run --bin vs_bmc   -- file.vs

VS IR comes from sv2vs:  ./sv2vs design.sv | cargo run --bin vs_bmc"
    );
}
