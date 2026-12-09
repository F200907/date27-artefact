//! `EXT(fuse)`: the quiescent NBA fold. **Beyond the paper** — an optimisation
//! with no semantic content, off by default ([`Fusion::Off`]).
//!
//! A step that writes no variable and leaves rule NBA as the only eligible
//! action commits `y` in the same transition, removing one micro-step per
//! settling region. Like `--jump-to-deadline` and unlike `--deterministic` it
//! does not weaken a `HOLDS`: the elided state has exactly one successor.
//!
//! The post-state is then emitted in two layers — `$step_*` is what the step
//! alone produces, `$new_*` is that with the commit on top — and that layering
//! is the one part of this extension that is not in this file:
//! [`Relation::render`] interposes it when [`Relation::fused`] is set, because
//! the redirect *is* the two layers. Two smaller pieces are likewise woven into
//! `rules.rs`, each marked `EXT(fuse)`: `p{i}$wake` gains a firing-process arm
//! (under the fold the wake does apply to the process that just fired, since the
//! step and the commit are two actions in one transition), and it is then keyed
//! on `p{i}$base_pc`, the position the step leaves.
//!
//! What `fuse_nba` is: the same three premises the eligibility `INVAR` gives
//! `sched = nba`, read one step later — on `p{i}$base_flag` / `p{i}$base_deadline`
//! (the status and deadline the step leaves, before `upd_v`'s wake) and on
//! `{m}$nba_step_pending`. When they hold, rule NBA is the only action the
//! intermediate state has, so that state has exactly one successor.
//!
//! `quiet_step` is the side condition that makes the composition exact: with no
//! variable moved by the step, `σ` and the intermediate state agree on every
//! value rail, so `trigger(ee, ·, ·)` and `$chg` — both two-point comparisons
//! already emitted against `$new_*` — read the commit and nothing else.
//!
//! `sched_is_step` restricts the fold to a process or bundle action. The other
//! three `sched` values are excluded by their own premises anyway (rule NBA
//! empties `y`; `zero_delay` makes a process ready; `time` requires `y = ∅`).

use super::super::*;

pub(crate) fn fuse_nba(m: &Model, r: &mut Relation) {
    r.fused = true;
    // `quiet_step`'s terms. Only a variable some step can write immediately can
    // break it: without such a write the step's post-state is `σ(v)` by
    // construction under `sched_is_step`, so the term is constantly true and
    // nuXmv does not fold it away. Since `quiet_step` feeds every variable's
    // `$new_val`, a redundant term couples variables the relation had kept
    // independent. `Relation::step_written` is that set, which is why every rule
    // writes `x` through `Relation::write_x`.
    let mut quiet: Vec<String> = Vec::new();
    let mut pending_step: Vec<String> = Vec::new();
    for (name, _) in &m.vars {
        if m.free.contains(name) {
            continue;
        }
        let mu = mangle(name);
        if r.step_written.contains(name) {
            // Compared canonically against `σ`, exactly as `$chg` is, so an x
            // under junk value bits does not read as a change.
            emit!(
                r.defines,
                "  {mu}$step_chg := {};",
                m.rails_differ(&mu, "", "step_")
            );
            quiet.push(format!("(!{mu}$step_chg)"));
        }
        pending_step.push(format!("({mu}$nba_step_pending)"));
    }
    let quiet_step = if quiet.is_empty() {
        "TRUE".to_string()
    } else {
        quiet.join(" & ")
    };
    let ready_step = any_of(
        &(0..m.procs.len())
            .map(|i| format!("(p{i}$base_flag = ready)"))
            .collect::<Vec<_>>(),
    );
    let zero_due_step = any_of(
        &(0..m.procs.len())
            .map(|i| {
                format!(
                    "(p{i}$base_flag = delayed & {})",
                    m.deadline_due_now(&format!("p{i}$base_deadline"))
                )
            })
            .collect::<Vec<_>>(),
    );
    let steps = any_of(
        &m.sched_values()
            .into_iter()
            .filter(|v| !matches!(v.as_str(), "nba" | "zero_delay" | "time"))
            .map(|v| format!("(sched = {v})"))
            .collect::<Vec<_>>(),
    );
    emit!(r.defines, "  sched_is_step := {steps};");
    emit!(r.defines, "  quiet_step := {quiet_step};");
    emit!(r.defines, "  any_ready_step := {ready_step};");
    emit!(
        r.defines,
        "  nba_pending_step := {};",
        any_of(&pending_step)
    );
    emit!(r.defines, "  zero_delay_due_step := {zero_due_step};");
    emit!(
        r.defines,
        "  fuse_nba := (sched_is_step & quiet_step & !any_ready_step \
         & nba_pending_step & !zero_delay_due_step);"
    );
}
