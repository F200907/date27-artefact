//! Drives nuXmv and reads back a BMC verdict: give it an SMV string (or, via
//! [`check_ir`], VS IR) and a bound `k`, get back a typed [`Verdict`]: a
//! bounded pass or a counterexample trace.
//!
//! Runs on the SAT path (`go_bmc` + `check_*_bmc`). Every run issues both
//! `check_invar_bmc_inc -a falsification -k N` (for the `INVARSPEC !a`
//! assertion property) and `check_ltlspec_bmc -k N` (for `LTLSPEC` safety
//! properties); a command whose spec kind is absent from the model is a
//! harmless no-op. Every variable the encoder emits is a word, a boolean, a
//! range or an enum, so the model is already propositional and bit-blasting
//! is exact.
//!
//! Verdict markers (nuXmv 2.2.0): a pass prints `-- no proof or
//! counterexample found with bound N` for every bound and no `is false`
//! line; a violation prints an `is false` line followed by a `Trace Type:
//! Counterexample` block. [`parse_verdict`] keys on the tail both engines
//! share, so output recorded under MathSAT still reads the same.
//!
//! A nuXmv timeout is not a pass. The watchdog (see [`bmc_timeout`]) kills a
//! run past its budget; that is [`NuxmvError::TimedOut`], never
//! [`Verdict::Holds`]. nuXmv prints a bounded-pass line for each bound it
//! completes, so a killed run's last one is for a smaller bound than was
//! asked for.
//!
//! A `Holds` must be read with `assert reached`. [`check_progress`] runs
//! each [`Probe`] to answer the question a bare verdict can't: was the
//! design's assertion ever reached? A `Holds` whose assertion was never
//! reached is vacuous.

use crate::encode::{DivisorEncoding, EncodeOptions, Probe};
use std::fmt;
use std::io::{self, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);

/// The watchdog budget for one nuXmv run: `$BMC_TIMEOUT` in whole
/// seconds, or [`DEFAULT_TIMEOUT`]. Each progress probe is its own run and
/// gets the full budget, not a share of it.
///
/// Configurable because real bounds can sit right against the default; read
/// once per process, so setting the variable after the first run has no
/// effect.
pub fn bmc_timeout() -> Duration {
    static TIMEOUT: OnceLock<Duration> = OnceLock::new();
    *TIMEOUT.get_or_init(|| {
        match parse_timeout(std::env::var("BMC_TIMEOUT").ok().as_deref()) {
            Ok(d) => d,
            // Loud, not silent: a misspelled budget must not quietly fall back.
            Err(msg) => {
                eprintln!("vs_bmc: {msg}; using {}s", DEFAULT_TIMEOUT.as_secs());
                DEFAULT_TIMEOUT
            }
        }
    })
}

/// `$BMC_TIMEOUT` as a duration, or the message to complain with.
///
/// Zero is rejected too: it would kill every run before nuXmv said anything.
fn parse_timeout(raw: Option<&str>) -> Result<Duration, String> {
    let Some(raw) = raw else {
        return Ok(DEFAULT_TIMEOUT);
    };
    match raw.trim().parse::<u64>() {
        Ok(secs) if secs > 0 => Ok(Duration::from_secs(secs)),
        _ => Err(format!(
            "ignoring BMC_TIMEOUT={raw:?} (want whole seconds > 0)"
        )),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceState {
    pub label: String,
    /// `(variable, value)` assignments printed for this state, in order
    pub assignments: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Holds {
        bound: usize,
    },
    Violated {
        trace: Vec<TraceState>,
    },
    /// `!a` proved over every reachable state, with a witness that the
    /// design's assertion is reachable: the opt-in IC3 path only.
    ///
    /// Not `Holds { bound }`: there is no bound, and putting one in the field
    /// a reader is told to check would be a lie. The proof is still a proof
    /// over states with `t <= time_bound`, which is why that travels with it.
    Proved {
        /// State count of the probe refutation that witnesses the assertion
        /// being reached. IC3 does not promise a shortest path, so this is
        /// evidence that a witness exists at that depth, not the depth.
        witness: usize,
        /// The design's `t` bound: the edge of what was proved. `None` under
        /// EXT(relative-time), which has no clock and therefore no edge.
        time_bound: Option<usize>,
    },
    /// IC3 proved the design's assertion is unreachable in every reachable
    /// state: `INVARSPEC !seen` holds unboundedly.
    ///
    /// Neither a pass nor an error but a finding about the design: its
    /// assertion is dead code. Only the bounded probe's weaker "no witness
    /// within `k`" can be blamed on too small a `k`; this cannot.
    Vacuous {
        time_bound: Option<usize>,
    },
}

/// One `check_invar_ic3` answer. Unbounded, so it carries no bound. That is
/// the reason it is not a [`Verdict`]: on the probe model `False` is the good
/// news, so which verdict an answer maps to depends on which model was
/// queried, and only the caller knows that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ic3Answer {
    /// `-- invariant <spec>  is true`
    True,
    /// `-- invariant <spec>  is false`, with its counterexample.
    False { trace: Vec<TraceState> },
}

#[derive(Debug)]
pub enum NuxmvError {
    Io(io::Error),
    Indeterminate(String),
    /// The watchdog killed nuXmv at `after` before it finished. An error,
    /// not a [`Verdict`]: it must never be conflated with `Holds`, since a
    /// killed run has usually printed a bounded-pass line for a smaller bound.
    TimedOut {
        after: Duration,
    },
}

impl From<io::Error> for NuxmvError {
    fn from(e: io::Error) -> Self {
        NuxmvError::Io(e)
    }
}

impl fmt::Display for NuxmvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NuxmvError::Io(e) => write!(f, "nuXmv IO error: {e}"),
            NuxmvError::Indeterminate(out) => {
                write!(f, "nuXmv produced no verdict; output was:\n{out}")
            }
            NuxmvError::TimedOut { after } => write!(
                f,
                "nuXmv did not finish within {}s and was killed; no verdict. \
                 Any bounded-pass line it had printed is for a smaller bound \
                 than requested, so this is NOT a proof. Raise $BMC_TIMEOUT or \
                 lower $BMC_K.",
                after.as_secs()
            ),
        }
    }
}

impl std::error::Error for NuxmvError {}

#[derive(Debug)]
pub enum CheckError {
    Parse(crate::ParseError),
    Encode(crate::encode::EncodeError),
    Nuxmv(NuxmvError),
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CheckError::Parse(e) => write!(f, "IR parse error: {e:?}"),
            CheckError::Encode(e) => write!(f, "encoder error: {e}"),
            CheckError::Nuxmv(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CheckError {}

fn nuxmv_bin() -> String {
    std::env::var("NUXMV").unwrap_or_else(|_| "nuXmv".to_string())
}

pub fn nuxmv_available() -> bool {
    Command::new(nuxmv_bin())
        .arg("-help")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

/// Raise the child's stack rlimit to its hard limit before `exec`.
///
/// nuXmv walks a model with recursive descent, so a big flat model overflows
/// the default 8 MB stack and the process dies with SIGSEGV during `go_msat`,
/// before any bound is attempted, and identically at `k = 0`, so it reads
/// like a size limit and is not one. Measured on a 6.3 MB model: SIGSEGV at
/// every `k` with the default stack, model built and bound 0 checked with the
/// limit raised.
///
/// Soft-to-hard, not "unlimited": the hard limit is the one the operator
/// actually chose, and the caller's `ulimit -v` still bounds a runaway.
/// Failures are ignored: a child that keeps the default stack is exactly
/// today's behaviour, so this can only help.
fn raise_stack_limit(cmd: &mut Command) -> &mut Command {
    use std::os::unix::process::CommandExt;
    // SAFETY: `getrlimit`/`setrlimit` are bare syscalls, hence
    // async-signal-safe, which is the whole requirement on a `pre_exec` hook.
    unsafe {
        cmd.pre_exec(|| {
            let mut lim = std::mem::zeroed::<libc::rlimit>();
            if libc::getrlimit(libc::RLIMIT_STACK, &mut lim) == 0 && lim.rlim_cur < lim.rlim_max {
                lim.rlim_cur = lim.rlim_max;
                libc::setrlimit(libc::RLIMIT_STACK, &lim);
            }
            Ok(())
        })
    }
}

/// Run `nuXmv -source cmd.txt model.smv` in `dir`, draining both pipes on
/// threads (so a full pipe can't deadlock) and killing the child past `timeout`.
/// Returns the combined stdout+stderr.
fn run_process(bin: &str, dir: &Path, timeout: Duration) -> io::Result<String> {
    let mut cmd = Command::new(bin);
    cmd.arg("-source")
        .arg("cmd.txt")
        .arg("model.smv")
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = raise_stack_limit(&mut cmd).spawn()?;

    let mut out_pipe = child.stdout.take().expect("piped stdout");
    let mut err_pipe = child.stderr.take().expect("piped stderr");
    let h_out = thread::spawn(move || {
        let mut s = String::new();
        let _ = out_pipe.read_to_string(&mut s);
        s
    });
    let h_err = thread::spawn(move || {
        let mut s = String::new();
        let _ = err_pipe.read_to_string(&mut s);
        s
    });

    let start = Instant::now();
    let timed_out = loop {
        if child.try_wait()?.is_some() {
            break false;
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            break true;
        }
        thread::sleep(Duration::from_millis(25));
    };

    let mut combined = h_out.join().unwrap_or_default();
    combined.push_str(&h_err.join().unwrap_or_default());
    if timed_out {
        combined.push_str(&timeout_marker(timeout));
    }
    Ok(combined)
}

/// The watchdog's fingerprint in the captured output, read back by
/// [`timeout_after`]; in-band so any caller holding just the text sees it.
const TIMEOUT_MARKER_PREFIX: &str = "[vs_bmc: nuXmv killed after ";
const TIMEOUT_MARKER_SUFFIX: &str = "s timeout]";

fn timeout_marker(after: Duration) -> String {
    format!(
        "\n{TIMEOUT_MARKER_PREFIX}{}{TIMEOUT_MARKER_SUFFIX}\n",
        after.as_secs()
    )
}

/// `Some(budget)` if `output` carries the watchdog marker.
fn timeout_after(output: &str) -> Option<Duration> {
    let rest = output.split(TIMEOUT_MARKER_PREFIX).nth(1)?;
    // The prefix alone decides; a malformed duration falls back to the
    // budget rather than `None`, so it can't turn a kill back into a verdict.
    Some(
        rest.split_once(TIMEOUT_MARKER_SUFFIX)
            .and_then(|(secs, _)| secs.parse().ok())
            .map_or_else(bmc_timeout, Duration::from_secs),
    )
}

/// nuXmv's own fingerprint for "a command failed, so the rest of the script
/// never ran". It follows every fatal command error, including the model-build
/// errors that can land after some bounds have already been reported.
const ABORT_MARKER: &str = "aborting '";

/// A violation wins over a pass: a run can print several `no counterexample`
/// lines before the bound at which it finds `is false`.
pub fn parse_verdict(output: &str, k: usize) -> Result<Verdict, NuxmvError> {
    // Checked first: a killed run's last "no counterexample" line is for a
    // smaller bound, and a truncated "is false" may be mid-trace; neither
    // is salvageable.
    if let Some(after) = timeout_after(output) {
        return Err(NuxmvError::TimedOut { after });
    }
    // Same reasoning for a run nuXmv abandoned itself. It can abort after
    // printing bounded passes, since a model-build error surfaces at the first
    // bound that needs the offending expression, so the marker has to be
    // checked before the pass line, or a partial run banks a proof to a depth
    // it never reached.
    if output.contains(ABORT_MARKER) {
        return Err(NuxmvError::Indeterminate(output.to_string()));
    }
    if output.contains("is false") {
        Ok(Verdict::Violated {
            trace: parse_trace(output),
        })
    } else if output.contains("counterexample found with bound") {
        // `check_invar_bmc_inc` says "no proof or counterexample found with
        // bound k", `msat_check_invar_bmc` said "no counterexample found with
        // bound k". Both mean BMC completed the bound without a
        // counterexample; the shared tail is what we key on, so a run
        // recorded under either engine reads the same.
        Ok(Verdict::Holds { bound: k })
    } else {
        Err(NuxmvError::Indeterminate(output.to_string()))
    }
}

/// Read one `check_invar_ic3` run.
///
/// Keys only on `is true` / `is false`. IC3 prints `-- no proof or
/// counterexample found with bound N` for each frame it clears before
/// converging, and that is the line [`parse_verdict`] banks a
/// [`Verdict::Holds`] on, so sharing the bounded parser would turn every
/// unconverged IC3 run into a pass at a bound nobody checked. Those lines are
/// ignored outright; a run with neither answer is indeterminate.
pub fn parse_ic3(output: &str) -> Result<Ic3Answer, NuxmvError> {
    // Same two salvage refusals as `parse_verdict`, first and for the same
    // reasons: a kill can land mid-trace, and an abort means the rest of the
    // script never ran.
    if let Some(after) = timeout_after(output) {
        return Err(NuxmvError::TimedOut { after });
    }
    if output.contains(ABORT_MARKER) {
        return Err(NuxmvError::Indeterminate(output.to_string()));
    }
    if output.contains("is false") {
        Ok(Ic3Answer::False {
            trace: parse_trace(output),
        })
    } else if output.contains("is true") {
        Ok(Ic3Answer::True)
    } else {
        Err(NuxmvError::Indeterminate(output.to_string()))
    }
}

fn parse_trace(output: &str) -> Vec<TraceState> {
    let mut states = Vec::new();
    let mut cur: Option<TraceState> = None;
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("-> State:") {
            if let Some(done) = cur.take() {
                states.push(done);
            }
            let label = rest.trim().trim_end_matches("<-").trim().to_string();
            cur = Some(TraceState {
                label,
                assignments: Vec::new(),
            });
        } else if let Some(state) = cur.as_mut() {
            // Assigns are indented `    var = value`; `=` sets them apart from `Trace Type:` etc.
            if line.starts_with(char::is_whitespace) {
                if let Some((var, val)) = trimmed.split_once('=') {
                    state
                        .assignments
                        .push((var.trim().to_string(), val.trim().to_string()));
                }
            }
        }
    }
    if let Some(done) = cur.take() {
        states.push(done);
    }
    states
}

/// Counts rising (`0`/`x` to `1`) transitions of the design's `clk` port
/// across a counterexample trace: clock cycles, not the micro-steps the
/// bound and [`Progress`] are reported in.
///
/// A convenience over the curated demo set (`tests/sv/`), where every
/// clocked fixture's clock port is named `clk` by convention and matched via
/// `$clk$val`. Not a general clock-detection feature. Values are carried
/// forward across states because [`parse_trace`] hands back nuXmv's sparse
/// diff (a state only lists what changed). `x -> 1` counts as a rising edge
/// too (Verilog's own `posedge`): `clk` is a free input re-chosen at every
/// micro-step, so a bounded proof already covers glitches and mid-settle
/// toggles within the bound.
pub fn count_clock_cycles(trace: &[TraceState]) -> usize {
    let mut was_high = false;
    let mut cycles = 0;
    for state in trace {
        for (var, val) in &state.assignments {
            if var.ends_with("$clk$val") {
                let is_high = val.rsplit('_').next() == Some("1");
                if is_high && !was_high {
                    cycles += 1;
                }
                was_high = is_high;
            }
        }
    }
    cycles
}

/// Run BMC on an SMV model string up to bound `k`.
pub fn run_bmc(smv: &str, k: usize) -> Result<Verdict, NuxmvError> {
    let dir = TempDir::with_prefix("vs_bmc.")?;
    std::fs::write(dir.path().join("model.smv"), smv)?;
    std::fs::write(
        dir.path().join("cmd.txt"),
        format!(
            "go_bmc\n\
             check_invar_bmc_inc -a falsification -k {k}\n\
             check_ltlspec_bmc -k {k}\n\
             quit\n"
        ),
    )?;
    let output = run_process(&nuxmv_bin(), dir.path(), bmc_timeout())?;
    parse_verdict(&output, k)
}

/// Run IC3 on an SMV model string. Unbounded, so there is no `k`.
///
/// `go_bmc`, never `go`: IC3 needs `build_boolean_model`, which only `go_bmc`
/// does, and nuXmv's abort message names the wrong fix.
pub fn run_ic3(smv: &str) -> Result<Ic3Answer, NuxmvError> {
    let dir = TempDir::with_prefix("vs_bmc.ic3.")?;
    std::fs::write(dir.path().join("model.smv"), smv)?;
    std::fs::write(
        dir.path().join("cmd.txt"),
        "go_bmc\ncheck_invar_ic3\nquit\n",
    )?;
    let output = run_process(&nuxmv_bin(), dir.path(), bmc_timeout())?;
    parse_ic3(&output)
}

/// The opt-in unbounded verdict path: IC3 on `INVARSPEC !a`, and, only if
/// that proves, IC3 on the probe model as its non-vacuity witness.
///
/// The witness is unbounded on both sides, which a bounded `Probe` could never
/// be: "no witness within `k`" cannot separate unreachable from reachable at
/// 200, so pairing it with an unbounded proof would answer a different
/// question. Here `!seen` proving instead yields [`Verdict::Vacuous`], a
/// finding about the design rather than a demotion to "no claim".
///
/// The verdict query runs first and a refutation returns straight away: a
/// counterexample carries its own evidence and needs no witness.
///
/// This is never the default path; see [`check_ir_opts`], whose
/// `Holds { bound }` is the claim `paper/` and the case study are written
/// against.
pub fn check_ir_ic3(ir: &str, opts: EncodeOptions) -> Result<Verdict, CheckError> {
    let design = crate::check(ir).map_err(CheckError::Parse)?;

    // The divisor retry, at every query: nuXmv can refuse to build a model
    // whose divisor it folded to zero, and a probe must be encoded exactly as
    // the verdict was or it is evidence about a different transition system.
    let ask = |spec: Option<Probe>| -> Result<Ic3Answer, CheckError> {
        let encode = |divisors| match spec {
            Some(probe) => {
                crate::encode::encode_probe_opts(&design, probe, EncodeOptions { divisors, ..opts })
            }
            None => crate::encode::encode_opts(&design, EncodeOptions { divisors, ..opts }),
        };
        let smv = encode(opts.divisors).map_err(CheckError::Encode)?;
        match run_ic3(&smv) {
            Err(e) if folded_a_divisor(&e) => {
                let smv = encode(DivisorEncoding::Opaque).map_err(CheckError::Encode)?;
                run_ic3(&smv).map_err(CheckError::Nuxmv)
            }
            other => other.map_err(CheckError::Nuxmv),
        }
    };

    if let Ic3Answer::False { trace } = ask(None)? {
        return Ok(Verdict::Violated { trace });
    }
    // `!a` proved. Worthless until the assertion is known to be reachable.
    // EXT(relative-time): no clock, so no horizon to report. The scope line is
    // the difference between a proof about the design and a proof about how
    // long the model let the design run, so it is not optional colour.
    let time_bound = if opts.time.has_absolute_clock() {
        Some(crate::encode::time_bound(&design, opts).map_err(CheckError::Encode)?)
    } else {
        None
    };
    Ok(match ask(Some(Probe::AssertReached))? {
        Ic3Answer::False { trace } => Verdict::Proved {
            witness: trace.len(),
            time_bound,
        },
        Ic3Answer::True => Verdict::Vacuous { time_bound },
    })
}

/// Parse `ir`, encode it at the configuration the paper is written against,
/// and run BMC to bound `k`.
pub fn check_ir(ir: &str, k: usize) -> Result<Verdict, CheckError> {
    check_ir_opts(ir, k, EncodeOptions::default())
}

/// [`check_ir`] at a chosen [`EncodeOptions`].
///
/// What the answer is a claim about depends on `order`: a `Violated` is a
/// counterexample at any instantiation of `<_σ`, while a `Holds` under
/// [`SchedOrder::Source`](crate::encode::SchedOrder::Source) is a claim about
/// that scheduler only.
pub fn check_ir_opts(ir: &str, k: usize, opts: EncodeOptions) -> Result<Verdict, CheckError> {
    let design = crate::check(ir).map_err(CheckError::Parse)?;
    let smv = crate::encode::encode_opts(&design, opts).map_err(CheckError::Encode)?;
    match run_bmc(&smv, k) {
        Err(e) if folded_a_divisor(&e) => {
            let smv = crate::encode::encode_opts(
                &design,
                EncodeOptions {
                    divisors: DivisorEncoding::Opaque,
                    ..opts
                },
            )
            .map_err(CheckError::Encode)?;
            run_bmc(&smv, k).map_err(CheckError::Nuxmv)
        }
        other => other.map_err(CheckError::Nuxmv),
    }
}

/// The model-build refusal [`DivisorEncoding::Opaque`] exists to answer: nuXmv
/// declining a `/` whose divisor the encoder made non-zero.
///
/// Read off the run rather than predicted, because no cheap syntactic predictor
/// exists; see [`OpaqueDivisors`](crate::encode). nuXmv reports it while
/// flattening, before any bound is attempted, so a design that never trips it
/// pays nothing and one that does pays a sub-second aborted run. Keyed on the
/// abort and the message: an abort from anything else must stay indeterminate,
/// and a re-encoding would not fix it.
fn folded_a_divisor(err: &NuxmvError) -> bool {
    matches!(err, NuxmvError::Indeterminate(out) if out.contains("Division by zero"))
}

/// Run one [`Probe`] and report the depth at which its witness appears.

///
/// Inverted with respect to [`Verdict`]: a probe is an invariant a healthy
/// model violates, so `Violated` becomes `Some(depth)`, the witness trace's
/// state count, one more than the micro-steps it took, and a bounded
/// `Holds` becomes `None` ("no witness within `k`"). A probe that runs out
/// of budget is `Err(TimedOut)`, never `Ok(None)`: those are different
/// answers, and only the second is evidence.
pub fn run_probe(smv: &str, k: usize) -> Result<Option<usize>, NuxmvError> {
    match run_bmc(smv, k)? {
        Verdict::Violated { trace } => Ok(Some(trace.len())),
        Verdict::Holds { .. } => Ok(None),
        // `run_bmc` builds only the two bounded verdicts; the unbounded pair
        // comes from `run_ic3`. Spelled out rather than wildcarded so a third
        // bounded verdict would have to be handled here on purpose.
        v @ (Verdict::Proved { .. } | Verdict::Vacuous { .. }) => {
            unreachable!("bounded run produced an unbounded verdict: {v:?}")
        }
    }
}

/// What [`check_progress`] found about a design at a bound: the evidence
/// that turns a bare `Holds` into a bounded proof. Read `assert_reached`
/// first; `time_advanced` is colour, not a health check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    /// The bound every probe ran at, the same `k` as the verdict's.
    pub bound: usize,
    /// `Some(depth)` if some `assert(e)` is evaluated within the bound.
    /// `None` is the vacuity alarm: a companion `Holds` then proves nothing,
    /// because no assertion in the design was ever reached.
    pub assert_reached: Option<usize>,
    /// `Some(depth)` if simulation time leaves 0 within the bound (the
    /// design went quiescent). A dead model reports `yes` immediately; a
    /// healthy one reports `no` at too small a bound; neither is a fault.
    pub time_advanced: Option<usize>,
}

impl fmt::Display for Progress {
    /// e.g. `progress: assert reached=yes (witness depth 7 states / 6
    /// micro-steps), time advanced=no`. Both units are spelled out so a
    /// state count is never mistaken for a step count or a clock cycle.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn yes_no(d: Option<usize>) -> String {
            match d {
                Some(depth) => format!(
                    "yes (witness depth {depth} states / {} micro-steps)",
                    depth.saturating_sub(1)
                ),
                None => "no".to_string(),
            }
        }
        write!(
            f,
            "progress: assert reached={}, time advanced={}",
            yes_no(self.assert_reached),
            yes_no(self.time_advanced)
        )
    }
}

/// Run every [`Probe`] over `ir` at bound `k`.
///
/// Separate from [`check_ir`]: each probe is its own nuXmv run (see
/// [`Probe`]), and a diagnostic must never change the verdict or exit code.
pub fn check_progress(ir: &str, k: usize) -> Result<Progress, CheckError> {
    check_progress_opts(ir, k, EncodeOptions::default())
}

/// [`check_progress`] at a chosen [`EncodeOptions`]. Pass the verdict run's
/// own options, in every field: non-vacuity evidence is only evidence about
/// the model it was measured on.
pub fn check_progress_opts(
    ir: &str,
    k: usize,
    opts: EncodeOptions,
) -> Result<Progress, CheckError> {
    let design = crate::check(ir).map_err(CheckError::Parse)?;
    // Same retry as `check_ir_opts`, for the same reason `opts` is threaded
    // through: a probe is evidence only about the model the verdict was
    // computed over, and the verdict run falls back on exactly this signal.
    let depth = |probe| -> Result<Option<usize>, CheckError> {
        let smv =
            crate::encode::encode_probe_opts(&design, probe, opts).map_err(CheckError::Encode)?;
        match run_probe(&smv, k) {
            Err(e) if folded_a_divisor(&e) => {
                let smv = crate::encode::encode_probe_opts(
                    &design,
                    probe,
                    EncodeOptions {
                        divisors: DivisorEncoding::Opaque,
                        ..opts
                    },
                )
                .map_err(CheckError::Encode)?;
                run_probe(&smv, k).map_err(CheckError::Nuxmv)
            }
            other => other.map_err(CheckError::Nuxmv),
        }
    };
    Ok(Progress {
        bound: k,
        assert_reached: depth(Probe::AssertReached)?,
        time_advanced: depth(Probe::TimeAdvanced)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIOLATED_OUTPUT: &str = "\
-- no counterexample found with bound 0
-- specification  G t < 5  is false
-- as demonstrated by the following execution sequence
Trace Type: Counterexample
  -> State: 1.1 <-
    t = 0
  -> State: 1.2 <-
    t = 1
";

    const HOLDS_OUTPUT: &str = "\
-- no proof or counterexample found with bound 0
-- no proof or counterexample found with bound 1
-- no proof or counterexample found with bound 2
";

    /// What `msat_check_invar_bmc` printed before the engine moved to
    /// `check_invar_bmc_inc`. Still accepted: the phrasing is the engine's,
    /// and both mean the same thing: BMC completed the bound and found no
    /// counterexample.
    const HOLDS_OUTPUT_MSAT: &str = "\
-- no counterexample found with bound 0
-- no counterexample found with bound 1
-- no counterexample found with bound 2
";

    #[test]
    fn parse_verdict_reads_violation() {
        let v = parse_verdict(VIOLATED_OUTPUT, 8).unwrap();
        match v {
            Verdict::Violated { trace } => assert_eq!(trace.len(), 2),
            other => panic!("expected Violated, got {other:?}"),
        }
    }

    #[test]
    fn parse_verdict_reads_bounded_pass() {
        assert_eq!(
            parse_verdict(HOLDS_OUTPUT, 8).unwrap(),
            Verdict::Holds { bound: 8 }
        );
    }

    #[test]
    fn parse_verdict_still_reads_the_msat_phrasing_of_a_bounded_pass() {
        // The engine is a driver choice, not a claim about the model: a run
        // recorded under the old engine still parses to the same verdict.
        assert_eq!(
            parse_verdict(HOLDS_OUTPUT_MSAT, 8).unwrap(),
            Verdict::Holds { bound: 8 }
        );
    }

    #[test]
    fn parse_verdict_refuses_a_pass_from_a_killed_run() {
        // nuXmv completed bound 2 then was killed; Holds{8} would bank a proof
        // to a depth never reached.
        let killed = format!("{HOLDS_OUTPUT}{}", timeout_marker(Duration::from_secs(120)));
        match parse_verdict(&killed, 8) {
            Err(NuxmvError::TimedOut { after }) => assert_eq!(after.as_secs(), 120),
            other => panic!("expected TimedOut, got {other:?}"),
        }
    }

    #[test]
    fn parse_verdict_refuses_a_violation_from_a_killed_run() {
        // The kill can land mid-trace, so an `is false` line is not salvageable either.
        let killed = format!(
            "{VIOLATED_OUTPUT}{}",
            timeout_marker(Duration::from_secs(30))
        );
        assert!(matches!(
            parse_verdict(&killed, 8),
            Err(NuxmvError::TimedOut { .. })
        ));
    }

    #[test]
    fn parse_verdict_reads_a_pass_when_the_marker_is_absent() {
        // The twin of the two above: without the marker nothing changes.
        assert_eq!(
            parse_verdict(HOLDS_OUTPUT, 8).unwrap(),
            Verdict::Holds { bound: 8 }
        );
        assert!(matches!(
            parse_verdict(VIOLATED_OUTPUT, 8),
            Ok(Verdict::Violated { .. })
        ));
    }

    #[test]
    fn a_malformed_marker_still_reports_a_timeout() {
        // The prefix decides, not the number: a garbled duration still reports a timeout.
        let killed = format!("{HOLDS_OUTPUT}\n{TIMEOUT_MARKER_PREFIX}?!{TIMEOUT_MARKER_SUFFIX}\n");
        assert!(matches!(
            parse_verdict(&killed, 8),
            Err(NuxmvError::TimedOut { .. })
        ));
    }

    #[test]
    fn timeout_budget_comes_from_the_environment() {
        assert_eq!(parse_timeout(None), Ok(DEFAULT_TIMEOUT));
        assert_eq!(parse_timeout(Some("600")), Ok(Duration::from_secs(600)));
        assert_eq!(parse_timeout(Some(" 5\n")), Ok(Duration::from_secs(5)));
        // Zero and garbage are both refused, not silently accepted.
        assert!(parse_timeout(Some("0")).is_err());
        assert!(parse_timeout(Some("2m")).is_err());
        assert!(parse_timeout(Some("")).is_err());
    }

    /// The child really gets the raised limit, not just the call. Skipped when
    /// soft already equals hard, where there is nothing to raise and the
    /// assertion would say nothing.
    #[test]
    fn the_child_runs_with_the_stack_limit_raised_to_the_hard_limit() {
        let (soft, hard) = {
            // SAFETY: a bare syscall reading this process's own limits.
            let mut lim = unsafe { std::mem::zeroed::<libc::rlimit>() };
            let rc = unsafe { libc::getrlimit(libc::RLIMIT_STACK, &mut lim) };
            assert_eq!(rc, 0, "getrlimit failed");
            (lim.rlim_cur, lim.rlim_max)
        };
        if soft == hard {
            eprintln!("skipping: stack soft limit already equals hard limit");
            return;
        }
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg("ulimit -s").stdout(Stdio::piped());
        let out = raise_stack_limit(&mut cmd).output().expect("spawn sh");
        let got = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let want = if hard == libc::RLIM_INFINITY {
            "unlimited".to_string()
        } else {
            (hard / 1024).to_string()
        };
        assert_eq!(got, want, "child stack limit (`ulimit -s` reports KiB)");
    }

    #[test]
    fn parse_verdict_refuses_a_pass_from_an_aborted_run() {
        // nuXmv reported bounds 0..2 and then abandoned the script. A model
        // build error can surface at the first bound that needs the offending
        // expression, so bounded passes precede it. Holds{8} would be a proof
        // to a depth never reached.
        let aborted = format!(
            "{HOLDS_OUTPUT}file model.smv: Division by zero: 0ud8_0\n\
             aborting 'source cmd.txt'\n"
        );
        assert!(matches!(
            parse_verdict(&aborted, 8),
            Err(NuxmvError::Indeterminate(_))
        ));
    }

    /// The retry signal is that same abort, read one level up: a folded
    /// divisor is worth re-encoding for, and nothing else is.
    #[test]
    fn only_a_folded_divisor_asks_for_the_opaque_encoding() {
        let folded = format!(
            "{HOLDS_OUTPUT}file model.smv: Division by zero: 0ud8_0\n\
             aborting 'source cmd.txt'\n"
        );
        assert!(folded_a_divisor(&NuxmvError::Indeterminate(folded)));
        // Some other abort: re-encoding the divisors would not fix it, so the
        // run stays indeterminate rather than paying for a second nuXmv.
        let other = "file model.smv: line 3: undefined identifier\n\
                     aborting 'source cmd.txt'\n";
        assert!(!folded_a_divisor(&NuxmvError::Indeterminate(
            other.to_string()
        )));
        // A budget the model outgrew is not a model-build refusal.
        assert!(!folded_a_divisor(&NuxmvError::TimedOut {
            after: Duration::from_secs(1)
        }));
    }

    #[test]
    fn parse_verdict_refuses_a_violation_from_an_aborted_run() {
        // The twin: an `is false` printed before the abort is not salvageable
        // either, for the same reason a killed run's is not.
        let aborted = format!("{VIOLATED_OUTPUT}aborting 'source cmd.txt'\n");
        assert!(matches!(
            parse_verdict(&aborted, 8),
            Err(NuxmvError::Indeterminate(_))
        ));
    }

    /// Real `go_bmc; check_invar_ic3` output (nuXmv 2.2.0). The bound lines
    /// are IC3's own frame reports and precede convergence.
    const IC3_TRUE_OUTPUT: &str = "\
Warning: cannot assign value 33 to variable t
-- no proof or counterexample found with bound 4
-- no proof or counterexample found with bound 5
-- invariant t >= 0  is true
";

    const IC3_FALSE_OUTPUT: &str = "\
Warning: cannot assign value 33 to variable t
-- invariant t < 5  is false
-- as demonstrated by the following execution sequence
Trace Description: IC3 counterexample
Trace Type: Counterexample
  -> State: 1.1 <-
    t = 0
  -> State: 1.2 <-
    t = 1
";

    #[test]
    fn parse_ic3_reads_an_unbounded_proof() {
        assert_eq!(parse_ic3(IC3_TRUE_OUTPUT).unwrap(), Ic3Answer::True);
    }

    #[test]
    fn parse_ic3_reads_a_refutation_and_its_trace() {
        // IC3 renders its counterexample in BMC's own format, so `parse_trace`
        // reads it unchanged, verified on a real corpus file.
        match parse_ic3(IC3_FALSE_OUTPUT).unwrap() {
            Ic3Answer::False { trace } => {
                assert_eq!(trace.len(), 2);
                assert_eq!(trace[1].assignments, vec![("t".into(), "1".into())]);
            }
            other => panic!("expected False, got {other:?}"),
        }
    }

    /// IC3 prints `no proof or counterexample found with bound N` per frame
    /// it clears. That is the exact line [`parse_verdict`] banks a
    /// [`Verdict::Holds`] on, so an IC3 run that never converged must not read
    /// as a pass at a bound nobody checked.
    #[test]
    fn parse_ic3_refuses_to_read_a_bounded_pass_line_as_an_answer() {
        let unconverged = "\
-- no proof or counterexample found with bound 4
-- no proof or counterexample found with bound 5
";
        assert!(matches!(
            parse_ic3(unconverged),
            Err(NuxmvError::Indeterminate(_))
        ));
        // The bounded parser really would have banked it: this is the bug
        // the separate parser exists to prevent, not a hypothetical.
        assert_eq!(
            parse_verdict(unconverged, 8).unwrap(),
            Verdict::Holds { bound: 8 }
        );
    }

    #[test]
    fn parse_ic3_refuses_an_answer_from_a_killed_or_aborted_run() {
        // Same reasoning as the bounded parser: a kill can land mid-trace, and
        // an abort means the rest of the script never ran.
        let killed = format!(
            "{IC3_TRUE_OUTPUT}{}",
            timeout_marker(Duration::from_secs(60))
        );
        assert!(matches!(
            parse_ic3(&killed),
            Err(NuxmvError::TimedOut { .. })
        ));
        let aborted = format!("{IC3_TRUE_OUTPUT}aborting 'source cmd.txt'\n");
        assert!(matches!(
            parse_ic3(&aborted),
            Err(NuxmvError::Indeterminate(_))
        ));
    }

    #[test]
    fn parse_verdict_indeterminate_on_garbage() {
        assert!(matches!(
            parse_verdict("some syntax error\n", 8),
            Err(NuxmvError::Indeterminate(_))
        ));
    }

    #[test]
    fn parse_trace_extracts_labels_and_assignments() {
        let trace = parse_trace(VIOLATED_OUTPUT);
        assert_eq!(trace[0].label, "1.1");
        assert_eq!(trace[0].assignments, vec![("t".into(), "0".into())]);
        assert_eq!(trace[1].label, "1.2");
        assert_eq!(trace[1].assignments, vec![("t".into(), "1".into())]);
    }

    // Live nuXmv round-trips; skipped if nuXmv is absent.

    // The driver's models are finite-domain, so these are too: `t` counts to
    // a bound and stutters there. Below the bound `t` still counts 0, 1, 2,
    // ..., so every depth these tests pin is the depth an unbounded `t` gave.
    const SAFE_MODEL: &str = "\
MODULE main
VAR t : 0..32;
ASSIGN
  init(t) := 0;
  next(t) := case t < 32 : t + 1; TRUE : t; esac;
LTLSPEC G (t >= 0)
";

    const BUGGY_MODEL: &str = "\
MODULE main
VAR t : 0..32;
ASSIGN
  init(t) := 0;
  next(t) := case t < 32 : t + 1; TRUE : t; esac;
LTLSPEC G (t < 5)
";

    #[test]
    fn run_bmc_reports_bounded_pass() {
        if !nuxmv_available() {
            eprintln!("skipping: nuXmv not on PATH");
            return;
        }
        assert_eq!(run_bmc(SAFE_MODEL, 8).unwrap(), Verdict::Holds { bound: 8 });
    }

    #[test]
    fn run_bmc_reports_violation_with_trace() {
        if !nuxmv_available() {
            eprintln!("skipping: nuXmv not on PATH");
            return;
        }
        match run_bmc(BUGGY_MODEL, 8).unwrap() {
            Verdict::Violated { trace } => {
                assert!(!trace.is_empty());
                // last state is where t reaches 5.
                assert_eq!(
                    trace.last().unwrap().assignments,
                    vec![("t".into(), "5".into())]
                );
            }
            other => panic!("expected Violated, got {other:?}"),
        }
    }

    #[test]
    fn progress_renders_both_answers_on_one_line() {
        // `no` carries no depth: there is no witness to have one.
        assert_eq!(
            Progress {
                bound: 20,
                assert_reached: Some(7),
                time_advanced: None,
            }
            .to_string(),
            "progress: assert reached=yes (witness depth 7 states / 6 micro-steps), \
             time advanced=no"
        );
        assert_eq!(
            Progress {
                bound: 10,
                assert_reached: None,
                time_advanced: Some(3),
            }
            .to_string(),
            "progress: assert reached=no, time advanced=yes \
             (witness depth 3 states / 2 micro-steps)"
        );
    }

    fn clk_state(label: &str, val: &str) -> TraceState {
        TraceState {
            label: label.into(),
            assignments: vec![("top$clk$val".into(), val.into())],
        }
    }

    #[test]
    fn count_clock_cycles_counts_rising_edges_only() {
        // 0 -> 1 -> 1 (no edge, still high) -> 0 -> 1: two rising edges.
        let trace = vec![
            clk_state("1.1", "0ud1_0"),
            clk_state("1.2", "0ud1_1"),
            clk_state("1.3", "0ud1_1"),
            clk_state("1.4", "0ud1_0"),
            clk_state("1.5", "0ud1_1"),
        ];
        assert_eq!(count_clock_cycles(&trace), 2);
    }

    #[test]
    fn count_clock_cycles_carries_values_forward_over_sparse_states() {
        // A state that omits `top$clk$val` must not reset the tracked level.
        let trace = vec![
            clk_state("1.1", "0ud1_0"),
            TraceState {
                label: "1.2".into(),
                assignments: vec![("sched".into(), "p0".into())],
            },
            clk_state("1.3", "0ud1_1"),
        ];
        assert_eq!(count_clock_cycles(&trace), 1);
    }

    #[test]
    fn count_clock_cycles_counts_unknown_to_high_as_an_edge() {
        // Verilog's own `posedge`: x -> 1 counts too; `clk` can start unknown.
        let trace = vec![clk_state("1.1", "0ud1_1")];
        assert_eq!(count_clock_cycles(&trace), 1);
    }

    #[test]
    fn count_clock_cycles_ignores_non_clk_variables() {
        let trace = vec![TraceState {
            label: "1.1".into(),
            assignments: vec![("top$q$val".into(), "0ud1_1".into())],
        }];
        assert_eq!(count_clock_cycles(&trace), 0);
    }

    #[test]
    fn run_probe_inverts_the_verdict() {
        // Inverted: nuXmv's counterexample is the witness, so `Violated`
        // becomes a depth and a bounded `Holds` becomes "no witness".
        if !nuxmv_available() {
            eprintln!("skipping: nuXmv not on PATH");
            return;
        }
        // `INVARSPEC t < 5` falls at t = 5, six states in (state count, not transition count).
        assert_eq!(run_probe(INVAR_BUGGY_MODEL, 8).unwrap(), Some(6));
        // `INVARSPEC t >= 0` is never falsified: no witness.
        assert_eq!(run_probe(INVAR_SAFE_MODEL, 8).unwrap(), None);
    }

    const INVAR_SAFE_MODEL: &str = "\
MODULE main
VAR t : 0..32;
ASSIGN
  init(t) := 0;
  next(t) := case t < 32 : t + 1; TRUE : t; esac;
INVARSPEC t >= 0
";

    const INVAR_BUGGY_MODEL: &str = "\
MODULE main
VAR t : 0..32;
ASSIGN
  init(t) := 0;
  next(t) := case t < 32 : t + 1; TRUE : t; esac;
INVARSPEC t < 5
";

    #[test]
    fn run_bmc_reports_bounded_pass_for_invarspec() {
        if !nuxmv_available() {
            eprintln!("skipping: nuXmv not on PATH");
            return;
        }
        // Exercises `msat_check_invar_bmc -a falsification`.
        assert_eq!(
            run_bmc(INVAR_SAFE_MODEL, 8).unwrap(),
            Verdict::Holds { bound: 8 }
        );
    }

    #[test]
    fn run_bmc_reports_violation_with_trace_for_invarspec() {
        if !nuxmv_available() {
            eprintln!("skipping: nuXmv not on PATH");
            return;
        }
        match run_bmc(INVAR_BUGGY_MODEL, 8).unwrap() {
            Verdict::Violated { trace } => {
                assert!(!trace.is_empty());
                assert_eq!(
                    trace.last().unwrap().assignments,
                    vec![("t".into(), "5".into())]
                );
            }
            other => panic!("expected Violated, got {other:?}"),
        }
    }
}
