//! `EXT(relative-time)`: deadlines as countdowns and no absolute `t`. Spec for
//! `ext/relative_time.rs`.
//!
//! The property these tests exist for is **scaling invariance**: multiplying
//! every delay in a design by `c > 0` is unobservable in the semantics, and
//! under the absolute encoding it moves `time_bound` and can therefore change a
//! verdict. Under this one it changes nothing but the constants.

use super::*;

/// Whether the model declares an absolute clock. Not [`var_declarations`]:
/// `t`'s line carries a trailing `-- simulation time` comment, so it does not
/// end in `;` and that helper never matches it.
fn declares_absolute_clock(smv: &str) -> bool {
    smv.lines().map(str::trim).any(|l| l.starts_with("t : "))
}

/// `always #d` — the clock generator, and the shape `time_bound` truncates
/// after one period at every `d >= TIME_BOUND`.
fn clock_ir(d: usize) -> String {
    format!(
        "( block 0 ( always ( delay {d} ( := top.clk ( ~ top.clk ) ) ) ) )\n\
         ( inputs )\n\
         ( declared top.clk[1] )\n"
    )
}

fn relative(design: &Design) -> String {
    encode_opts(
        design,
        EncodeOptions {
            time: TimeRule::Relative,
            ..EncodeOptions::default()
        },
    )
    .expect("encodable")
}

#[test]
fn relative_time_is_off_by_default() {
    // The rule `paper/` prints is the absolute one, so an unadorned `encode`
    // must still declare `t` and carry no countdown machinery.
    let smv = encode(&parse(TWO_DEADLINES_IR)).expect("encodable");
    assert!(
        declares_absolute_clock(&smv),
        "the default lost absolute time:\n{smv}"
    );
    assert!(!smv.contains("t$delta"), "the fold leaked into the default");
    assert!(
        !smv.contains("t$moved"),
        "the ghost leaked into the default"
    );
}

#[test]
fn relative_time_declares_no_absolute_clock() {
    // The whole point: with no `t` there is no `t$new` guard, so there is no
    // horizon for a design to be truncated at.
    let smv = relative(&parse(TWO_DEADLINES_IR));
    assert!(
        !declares_absolute_clock(&smv),
        "absolute time survived:\n{smv}"
    );
    assert!(
        !smv.contains("t$new"),
        "the saturating guard survived:\n{smv}"
    );
}

#[test]
fn a_countdown_is_sized_by_the_longest_single_delay() {
    // Absolute deadlines need `time_bound + max_delay`; a countdown is only
    // ever set to a literal `d <= max_delay` and only ever decreases, so the
    // domain is exact and the no-wrap argument needs no saturation.
    //
    // Delays 30 and 40: absolute wants 40 + 40 = 80 (7 bits), relative only
    // 40 (6 bits).
    let design = parse(TWO_DEADLINES_IR);
    let abs = encode(&design).expect("encodable");
    assert_eq!(
        var_declarations(&abs, "p1$deadline"),
        ["p1$deadline : unsigned word[7];"]
    );
    let rel = relative(&design);
    assert_eq!(
        var_declarations(&rel, "p1$deadline"),
        ["p1$deadline : unsigned word[6];"]
    );
}

#[test]
fn a_delay_parks_on_the_delay_itself_not_on_a_wake_time() {
    // Rule Delay: `p$deadline := d`, where the absolute rule writes `t + d`.
    let smv = relative(&parse(TWO_DEADLINES_IR));
    let dl = define_line(&smv, "next(p0$deadline)");
    assert!(
        dl.contains("0ud6_30") && !dl.contains("t + "),
        "expected the countdown to be the delay itself in:\n{dl}"
    );
}

#[test]
fn time_advances_by_the_smallest_pending_countdown() {
    // `delta = min{d : status(p) = delay_{i,d}}`, as the same prefix fold
    // `--jump-to-deadline` uses, so the text stays O(|P|). Seeded with
    // `max_delay` — the largest a countdown can be — so a deadline equal to
    // the seed still wins by `<=` at the wake test below.
    let smv = relative(&parse(TWO_DEADLINES_IR));
    assert_eq!(define_line(&smv, "t$due0").trim(), "t$due0 := 0ud6_40;");
    for i in 0..2 {
        let due = define_line(&smv, &format!("t$due{}", i + 1));
        assert!(
            due.contains(&format!("p{i}$flag = delayed & p{i}$deadline < t$due{i}")),
            "expected a min-fold step for p{i} in:\n{due}"
        );
    }
    // With nothing delayed there is no countdown to advance, so rule Time
    // self-loops rather than racing past deadlines not yet scheduled.
    let delta = define_line(&smv, "t$delta");
    assert!(
        delta.contains("sched = time & t$delayed_any : t$due2") && delta.contains("0ud6_0"),
        "expected a guarded delta in:\n{delta}"
    );
}

#[test]
fn every_pending_countdown_decrements_by_delta_and_the_smallest_wakes() {
    // The two halves of rule Time under this encoding. Subtraction cannot
    // underflow: `delta` is the minimum over exactly the deadlines being
    // decremented, and `sched = time` already requires `!zero_delay_due`, so
    // no delayed process sits at 0 and `delta >= 1`.
    let smv = relative(&parse(TWO_DEADLINES_IR));
    let dl = define_line(&smv, "next(p0$deadline)");
    assert!(
        dl.contains("sched = time & p0$flag = delayed") && dl.contains("p0$deadline - t$delta"),
        "expected the decrement in:\n{dl}"
    );
    let flag = define_line(&smv, "p0$base_flag");
    assert!(
        flag.contains("sched = time & p0$flag = delayed & p0$deadline = t$delta"),
        "expected the wake at delta in:\n{flag}"
    );
}

#[test]
fn a_zero_delay_is_still_due_immediately() {
    // `#0` is the zero-delay rule's business, not rule Time's. Absolutely it
    // reads `p$deadline = t`; relatively it reads `p$deadline = 0`. If this
    // drifts, rule Time's `delta >= 1` argument goes with it.
    let smv = relative(&parse(
        "( block 0 ( initial ( delay 0 ( := top.r 1'b1 ) ) ) )\n\
         ( inputs )\n\
         ( declared top.r[1] )\n",
    ));
    let due = define_line(&smv, "zero_delay_due");
    assert!(
        due.contains("p0$deadline = 0ud1_0"),
        "expected a countdown of 0 to be due now in:\n{due}"
    );
}

#[test]
fn the_clock_generator_is_not_truncated_after_one_period() {
    // Absolutely, `always #100` gets `time_bound = 100` and
    // exactly one edge — `t` saturates before the second deadline at 200.
    // Relatively there is no bound to saturate at.
    let abs = encode(&parse(&clock_ir(100))).expect("encodable");
    assert!(
        define_line(&abs, "t$new").contains("t < 0ud8_100"),
        "expected the absolute horizon in:\n{abs}"
    );
    let rel = relative(&parse(&clock_ir(100)));
    assert!(
        !declares_absolute_clock(&rel) && !rel.contains("t$new"),
        "the horizon survived:\n{rel}"
    );
    // The countdown is re-armed to the same literal every period, so the
    // number of periods the model can represent is not a function of `d`.
    assert!(
        define_line(&rel, "next(p0$deadline)").contains("0ud7_100"),
        "{rel}"
    );
}

#[test]
fn scaling_every_delay_changes_only_the_constants() {
    // The falsifiable statement. Absolutely, `#5` and `#100` are different
    // models — 6 edges against 1 — and IC3 answers PROVED on one and
    // DEAD-ASSERT on the other. Relatively the two models differ only in the
    // literal, so no verdict can depend on the scale.
    let five = relative(&parse(&clock_ir(5)));
    let hundred = relative(&parse(&clock_ir(100)));
    // The deadline word is 3 bits at `#5` and 7 at `#100`, so erase every
    // `0ud<w>_<v>` literal and every `word[<w>]` and compare what is left. What
    // must survive unchanged is the shape: same variables, same arms, same
    // guards, same fold.
    let shape = |smv: &str| -> String {
        let mut out = String::new();
        let mut rest = smv;
        loop {
            let lit = rest.find("0ud").map(|i| (i, "0ud", "<lit>"));
            let wid = rest.find("word[").map(|i| (i, "word[", "word[<w>]"));
            let next = match (lit, wid) {
                (Some(l), Some(w)) if w.0 < l.0 => Some(w),
                (Some(l), _) => Some(l),
                (None, w) => w,
            };
            let Some((i, head, mark)) = next else { break };
            out.push_str(&rest[..i]);
            out.push_str(mark);
            rest = &rest[i + head.len()..];
            let end = rest
                .find(|c: char| !c.is_ascii_digit() && c != '_')
                .unwrap_or(rest.len());
            // `word[` also has to lose its `]`.
            rest = &rest[end + usize::from(head == "word[")..];
        }
        out.push_str(rest);
        out
    };
    assert_eq!(
        shape(&five),
        shape(&hundred),
        "scaling every delay changed the model's shape"
    );
}

#[test]
fn the_time_advanced_probe_reads_a_ghost_instead_of_the_clock() {
    // `INVARSPEC t = 0` has no `t` to read. The question it asks — did any
    // time pass — is answered by a monotone ghost raised on the same
    // transition rule Time fires on.
    let design = parse(TWO_DEADLINES_IR);
    let rel = relative(&design);
    assert!(rel.contains("t$moved : boolean;"), "{rel}");
    assert!(
        rel.contains("t$moved = FALSE"),
        "the ghost must start unset:\n{rel}"
    );
    assert!(
        define_line(&rel, "next(t$moved)").contains("sched = time & t$delayed_any"),
        "{rel}"
    );
    let probe =
        encode_probe_opts(&design, Probe::TimeAdvanced, relative_opts()).expect("encodable");
    assert!(
        probe.contains("INVARSPEC !t$moved;"),
        "expected the ghost-reading probe in:\n{probe}"
    );
}

fn relative_opts() -> EncodeOptions {
    EncodeOptions {
        time: TimeRule::Relative,
        ..EncodeOptions::default()
    }
}

// A computed `#d`. The amount is a run-time value, so the countdown is the
// only encoding that can hold it: an absolute `t + d` has no constant to size
// the clock or the horizon from.

/// `#dly var = 1`, with `dly` an ordinary 4-bit variable.
const COMPUTED_DELAY_IR: &str = "\
        ( block 0 ( initial ( ls ( := top.dly 4'b0101 ) \
                                 ( delay top.dly ( := top.a 1'b1 ) ) ) ) )
        ( inputs ) ( declared top.dly[4] top.a[1] )";

#[test]
fn a_computed_delay_parks_on_the_amount_it_reads() {
    // §9.4.1: the amount is an expression, evaluated where the delay executes.
    // The countdown is that value, so the deadline arm must name `dly` rather
    // than any constant.
    let smv = relative(&parse(COMPUTED_DELAY_IR));
    let dl = define_line(&smv, "next(p0$deadline)");
    assert!(dl.contains("top$dly$val"), "{dl}");
    // The word has to be wide enough to hold every value `dly` can take, or
    // the countdown is silently truncated.
    assert!(
        smv.contains("p0$deadline : unsigned word[4];"),
        "expected a 4-bit deadline word in:\n{smv}"
    );
}

#[test]
fn an_unknown_computed_delay_is_zero_delay() {
    // §9.4.1: "If the delay expression evaluates to an unknown or
    // high-impedance value, it shall be interpreted as zero delay." Per
    // *value*, not per bit — `4'b1x01` is unknown, so it is 0 and not 4'b1001.
    let smv = relative(&parse(COMPUTED_DELAY_IR));
    let dl = define_line(&smv, "next(p0$deadline)");
    assert!(
        dl.contains("top$dly$kwn") && dl.contains("0ud4_0"),
        "expected the amount gated on being fully known:\n{dl}"
    );
}

#[test]
fn a_computed_delay_is_refused_under_the_absolute_clock() {
    // `t + d` needs `time_bound` to size `t` and to guard rule Time, and a
    // run-time amount gives no bound to compute. Refused rather than encoded
    // against a horizon it can overrun.
    let err = encode(&parse(COMPUTED_DELAY_IR)).expect_err("absolute clock cannot size this");
    let EncodeError::Unsupported(msg) = err else {
        panic!("expected an Unsupported refusal, got {err:?}");
    };
    assert!(
        msg.contains("--relative"),
        "the refusal must name the fix: {msg}"
    );
}
