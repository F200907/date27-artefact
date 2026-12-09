//! `vs_bmc`: run bounded model checking on VS IR.
//!
//! Reads VS IR from a file (first arg) or stdin, encodes it to SMV, and
//! prints the verdict for bound `K` (`$BMC_K`, default 10). Exit codes: `0`
//! pass, `1` counterexample, `2` pipeline/IO error, `3` nuXmv timed out,
//! `4` nuXmv gave no verdict on a model this crate handed it, `5` the design's
//! assertion is provably unreachable (`--ic3` only), `6` the encoder declined
//! the design on size (`$BMC_MAX_ATOMIC`).
//!
//! `4` is not `2`: nothing was refused. The encoder produced a model, nuXmv
//! took it and then failed on it: a solver limit, not coverage. Folding the
//! two together makes a coverage number mean two things at once. `6` is the
//! same argument one stage earlier: the design is well within the semantics
//! and the IR is well-formed, the model is simply bigger than this encoder
//! will build.
//!
//! A timeout is not a verdict: nuXmv's last bounded-pass line before a
//! `$BMC_TIMEOUT` kill is for a smaller bound than requested, so exit `3`
//! is never reported as `HOLDS`.
//!
//! Every run also prints a `progress:` line (`BMC_PROGRESS=0` to skip);
//! read `assert reached` first, since a `HOLDS` whose assertion was never
//! reached is vacuous. Bounds count scheduler micro-steps, not clock cycles;
//! a `VIOLATED` trace also reports an approximate clock-cycle count.
//!
//! `--deterministic` instantiates the scheduler priority order `<_σ` with
//! source order instead of leaving it empty. It changes what a `HOLDS`
//! means: see [`bmc_nuxmv::encode::SchedOrder`]. A counterexample is still a
//! counterexample; a bounded proof becomes a proof for one scheduler.
//!
//! `--ic3` swaps the bounded engine for `check_invar_ic3`, which answers
//! unboundedly. Under it `$BMC_K` is meaningless (there is no bound) and
//! `$BMC_PROGRESS=0` does not apply: the witness is not a diagnostic here but
//! half the verdict, so it always runs. Three outcomes beyond `VIOLATED`:
//! `PROVED` (exit `0`), `VACUOUS` (exit `5`: the assertion is provably
//! unreachable, so nothing was proved about it), and no answer at all (exit
//! `3`/`4`), which is IC3's characteristic failure: unlike BMC it has no
//! completed smaller bound to fall back on.
//!
//! `--jump-to-deadline` advances simulation time straight to the earliest
//! pending deadline instead of one tick at a time, which is what makes a
//! design whose stimulus runs to `#1000` reachable at a `k` a run will finish.
//! Unlike `--deterministic` it does not weaken `HOLDS`: the elided states are
//! ones in which no rule but Time is enabled. See
//! [`bmc_nuxmv::encode::TimeRule`].
//!
//! `--emit-smv` prints the SMV model to stdout and stops, without invoking
//! nuXmv at all: the model this run would have checked, under whichever
//! encode flags accompany it, so a hand-driven engine session is looking at
//! the same transition system the tool's verdict came from. Exit `0` once the
//! model is printed; a refusal still refuses (`2` for unparsable IR, `6` for
//! the encoder's size limit) and prints nothing on stdout.
//!
//! Two things are not in the printed file. The engine and the bound live in
//! nuXmv's command file, not the model, so `--ic3` and `$BMC_K` do not change
//! a byte of it: drive it with
//! `printf 'go_bmc\ncheck_invar_bmc_inc -a falsification -k 10\nquit\n'`, or
//! `check_invar_ic3` for the unbounded query. And this is the verdict model
//! (`INVARSPEC !a`); the `progress:` line's probes are separate models, which
//! `examples/dump_smv --probe-assert` prints.
//!
//! One caveat worth knowing before diffing a dump against a run: a real run
//! re-encodes with opaque divisors if nuXmv folds a `/` divisor to zero, a
//! retry keyed on the engine's output. `--emit-smv` never talks to the engine,
//! so it prints the first-attempt encoding.
//!
//! `--split-xz` gives `z` its own value instead of reading it as `x`, which is
//! what `===`, `!==` and a `case` label with `x`/`z` bits need to answer IEEE
//! 1800-2023 Table 11-11 rather than `1` for every pair of unknowns. It costs
//! no state: the rail pair already has a fourth code point, and the flag is
//! what stops the leaf from erasing it. It changes verdicts only for designs
//! that spell a `z`; on the rest the emitted model is byte-identical. See
//! [`bmc_nuxmv::encode::XzMode`].
//!
//! `--fuse-quiescent` lets a step that writes no variable and leaves rule
//! NBA as the only eligible action commit `y` in the same transition,
//! removing one micro-step per settling region. Like `--jump-to-deadline` and
//! unlike `--deterministic` it does not weaken `HOLDS`: the elided state has
//! exactly one successor. See [`bmc_nuxmv::encode::Fusion`].

use std::io::Read;
use std::process::ExitCode;

use bmc_nuxmv::encode::{
    CombStart, EncodeError, EncodeOptions, Fusion, SchedOrder, TimeRule, XzMode,
};
use bmc_nuxmv::nuxmv::{
    CheckError, NuxmvError, Verdict, check_ir_ic3, check_ir_opts, check_progress_opts,
    count_clock_cycles,
};

/// The verdict model for `ir`, exactly as [`check_ir_opts`] would encode it
/// on its first attempt: same `check`, same `encode_opts`, same errors, so
/// a dump and a run cannot drift apart.
fn emit(ir: &str, opts: EncodeOptions) -> Result<String, CheckError> {
    let design = bmc_nuxmv::check(ir).map_err(CheckError::Parse)?;
    bmc_nuxmv::encode::encode_opts(&design, opts).map_err(CheckError::Encode)
}

/// `--jump-to-deadline` and `--relative` are two answers to one question, so
/// asking for both is a mistake rather than a combination.
const TIME_RULE_CONFLICT: &str = "vs_bmc: --jump-to-deadline and --relative are \
two answers to the same question; --relative already advances to the earliest \
deadline";

/// The edge of an unbounded proof. Truncating `t` removes reachable states, so
/// a proof over the emitted model carries to an unbounded-time run only as far
/// as this line says it does.
fn scope(time_bound: Option<usize>) -> String {
    match time_bound {
        Some(n) => format!("states with t <= {n}"),
        // EXT(relative-time): deadlines are countdowns, nothing saturates, and
        // there is no horizon a design can be truncated at.
        None => "every reachable state; no time horizon (--relative)".to_string(),
    }
}

fn main() -> ExitCode {
    let mut opts = EncodeOptions::default();
    let mut path = None;
    let mut ic3 = false;
    let mut emit_smv = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--deterministic" => opts.order = SchedOrder::Source,
            "--comb-last" => opts.comb_start = CombStart::AfterProceduresStarted,
            // One knob, so the two are alternatives rather than a combination.
            // Refused rather than last-wins: silently dropping a flag that
            // moves the transition relation is the failure mode this pipeline
            // exists not to have. Repeating one flag is idempotent, so the
            // guard compares against what it is about to set, not against the
            // default.
            "--jump-to-deadline" if opts.time == TimeRule::Relative => {
                eprintln!("{TIME_RULE_CONFLICT}");
                return ExitCode::from(2);
            }
            "--relative" if opts.time == TimeRule::JumpToDeadline => {
                eprintln!("{TIME_RULE_CONFLICT}");
                return ExitCode::from(2);
            }
            "--jump-to-deadline" => opts.time = TimeRule::JumpToDeadline,
            "--relative" => opts.time = TimeRule::Relative,
            "--fuse-quiescent" => opts.fuse = Fusion::Quiescent,
            "--split-xz" => opts.xz = XzMode::Split,
            "--ic3" => ic3 = true,
            "--emit-smv" => emit_smv = true,
            other if other.starts_with("--") => {
                eprintln!("vs_bmc: unknown option {other}");
                return ExitCode::from(2);
            }
            other => path = Some(other.to_string()),
        }
    }

    let ir = match path {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("vs_bmc: cannot read {path}: {e}");
                return ExitCode::from(2);
            }
        },
        None => {
            let mut s = String::new();
            if let Err(e) = std::io::stdin().read_to_string(&mut s) {
                eprintln!("vs_bmc: cannot read stdin: {e}");
                return ExitCode::from(2);
            }
            s
        }
    };

    // Before `k` is even read: the bound is an argument to nuXmv's query, not
    // part of the model, and this path never issues one.
    if emit_smv {
        if ic3 {
            eprintln!(
                "vs_bmc: --emit-smv prints the model only; the engine choice \
                 (--ic3) is a command-file line, not part of it"
            );
        }
        return match emit(&ir, opts) {
            Ok(smv) => {
                print!("{smv}");
                ExitCode::SUCCESS
            }
            // Same split as the checking path below: a size refusal by the
            // encoder is `6`, everything else is a pipeline error.
            Err(CheckError::Encode(e @ EncodeError::TooLarge(_))) => {
                eprintln!("vs_bmc: ENCODE-LIMIT: {e}");
                ExitCode::from(6)
            }
            Err(e) => {
                eprintln!("vs_bmc: {e}");
                ExitCode::from(2)
            }
        };
    }

    let k = std::env::var("BMC_K")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);

    if ic3 && std::env::var_os("BMC_K").is_some() {
        eprintln!("vs_bmc: --ic3 answers unboundedly; ignoring BMC_K");
    }

    let verdict = if ic3 {
        check_ir_ic3(&ir, opts)
    } else {
        check_ir_opts(&ir, k, opts)
    };

    // Computed before printing so `progress:` sits under the verdict headline.
    // Never under `--ic3`: there the witness is half the verdict rather than a
    // diagnostic, so `check_ir_ic3` has already run it and a second, bounded
    // answer beside it would invite reading the two as one claim.
    let opted_out = ic3 || matches!(std::env::var("BMC_PROGRESS").as_deref(), Ok("0"));
    let progress = if opted_out || verdict.is_err() {
        None
    } else {
        match check_progress_opts(&ir, k, opts) {
            Ok(p) => Some(p.to_string()),
            Err(e) => {
                eprintln!("vs_bmc: progress diagnostic unavailable: {e}");
                None
            }
        }
    };

    match verdict {
        Ok(Verdict::Holds { bound }) => {
            println!("HOLDS: no counterexample up to bound {bound} micro-steps");
            if let Some(p) = progress {
                println!("{p}");
            }
            ExitCode::SUCCESS
        }
        // Both unbounded arms print the edge of what was proved: `t` saturates
        // at the design's bound, so neither claim reaches past it.
        Ok(Verdict::Proved {
            witness,
            time_bound,
        }) => {
            println!("PROVED: no counterexample in any reachable state (unbounded)");
            println!(
                "witness: assert reached=yes (IC3 refuted !seen; witness depth \
                 {witness} states / {} micro-steps)",
                witness.saturating_sub(1)
            );
            println!("scope: {}", scope(time_bound));
            ExitCode::SUCCESS
        }
        Ok(Verdict::Vacuous { time_bound }) => {
            println!(
                "VACUOUS: the design's assertion is unreachable in every reachable \
                 state, so nothing was proved about it"
            );
            println!("witness: assert reached=no (IC3 proved !seen, no larger bound would help)");
            println!("scope: {}", scope(time_bound));
            ExitCode::from(5)
        }
        Ok(Verdict::Violated { trace }) => {
            println!(
                "VIOLATED: counterexample in {} states / {} micro-steps \
                 (\u{2248}{} clock cycles)",
                trace.len(),
                trace.len().saturating_sub(1),
                count_clock_cycles(&trace)
            );
            if let Some(p) = progress {
                println!("{p}");
            }
            for st in &trace {
                let vals: Vec<String> = st
                    .assignments
                    .iter()
                    .map(|(v, x)| format!("{v}={x}"))
                    .collect();
                println!("  {}: {}", st.label, vals.join(", "));
            }
            ExitCode::FAILURE
        }
        Err(CheckError::Nuxmv(e @ NuxmvError::TimedOut { .. })) => {
            eprintln!("vs_bmc: TIMEOUT: {e}");
            ExitCode::from(3)
        }
        Err(CheckError::Nuxmv(e @ NuxmvError::Indeterminate(_))) => {
            eprintln!("vs_bmc: SOLVER-FAIL: {e}");
            ExitCode::from(4)
        }
        // The encoder's own resource limit. `6` for the same reason `4` is not
        // `2`: the IR was well-formed and nothing was refused as
        // unrepresentable, so this must not land in the column that counts
        // translator coverage.
        Err(CheckError::Encode(e @ EncodeError::TooLarge(_))) => {
            eprintln!("vs_bmc: ENCODE-LIMIT: {e}");
            ExitCode::from(6)
        }
        Err(e) => {
            eprintln!("vs_bmc: {e}");
            ExitCode::from(2)
        }
    }
}
