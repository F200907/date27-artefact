//! `EXT(relative-time)`: a deadline is a countdown and there is no absolute
//! clock. The third answer to "how does rule Time advance", after
//! [`TimeRule::Increment`] (what `paper/` prints) and
//! [`TimeRule::JumpToDeadline`].
//!
//! Off by default. `--relative` on `vs_bmc`.
//!
//! ```smv
//! DEFINE t$delayed_any := ((p0$flag = delayed) | (p1$flag = delayed));
//! DEFINE t$due0  := 0ud6_40;              -- max_delay, the largest countdown
//! DEFINE t$due1  := (case p0$flag = delayed & p0$deadline < t$due0
//!                      : p0$deadline; TRUE : t$due0; esac);
//! DEFINE t$due2  := (case p1$flag = delayed & p1$deadline < t$due1
//!                      : p1$deadline; TRUE : t$due1; esac);
//! DEFINE t$delta := (case sched = time & t$delayed_any : t$due2;
//!                    TRUE : 0ud6_0; esac);
//! ```
//!
//! and then, per parkable process, the two halves of rule Time: every pending
//! countdown loses `delta`, and the ones that reach zero wake.
//!
//! # Why there is no horizon
//!
//! `t` is what saturates. [`Model::rule_time`]'s `t < time_bound` guard is the
//! only thing stopping the clock, and `time_bound` is a syntactic sum over one
//! traversal of one body — so an `always` that delays, or a loop head under
//! `sv2vs --loops`, is truncated after a single period. Deleting `t` deletes
//! the guard, the bound and the truncation together. A countdown is re-armed to
//! the same literal every period, so how many periods the model can represent
//! is not a function of `d`.
//!
//! # Why this is a re-encoding and not a second semantics
//!
//! Nothing observes absolute time. `sv2vs` refuses `$time` in expression
//! position, the grammar has no time-valued expression, and the encoder's only
//! reader of `t` is the scheduler's own `p$deadline = t`. So
//! `σ ↦ (p$deadline − t)ₚ` is a bisimulation onto this model, and rule Time's
//! printed `t' = t + 1` is unaffected. The one thing that *did* read `t` for
//! its own sake is [`Probe::TimeAdvanced`], which reads the `t$moved` ghost
//! here instead.
//!
//! # Three obligations, and where each is discharged
//!
//! * **The subtraction cannot underflow.** `delta` is the minimum over exactly
//!   the countdowns being decremented, so every one of them is `>= delta`.
//! * **`delta >= 1` whenever it is applied.** A countdown of 0 is the 0-delay
//!   rule's business, and `sched = time` already requires `!zero_delay_due`
//!   (paper §Discussion, "Zero-delays"), so no delayed process sits at 0 when
//!   rule Time fires. Without that premise this rule would spin at `delta = 0`.
//! * **No state loses its successor.** With nothing delayed the fold would hand
//!   back its seed and race past deadlines no event-wake has scheduled yet, so
//!   `t$delta` is guarded on `t$delayed_any` and rule Time self-loops instead —
//!   the same self-loop `--jump-to-deadline` has, and the role `t` saturating
//!   played before.
//!
//! Seeding the fold with `max_delay` rather than a wider `+∞` keeps `t$delta`
//! inside the deadline word, and costs nothing: a countdown equal to the seed
//! still wakes, because the wake test is `p$deadline = t$delta` and the fold
//! leaves the seed in place exactly when no countdown is strictly smaller.

use super::super::*;

pub(crate) fn relative_time(m: &Model, r: &mut Relation) {
    let parkable = m.parkable();
    let delayed = any_of(
        &parkable
            .iter()
            .map(|i| format!("(p{i}$flag = delayed)"))
            .collect::<Vec<_>>(),
    );
    emit!(r.defines, "  t$delayed_any := {delayed};");
    emit!(r.defines, "  t$due0 := {};", m.time_const(m.max_delay));
    for (n, i) in parkable.iter().enumerate() {
        emit!(
            r.defines,
            "  t$due{} := (case p{i}$flag = delayed & p{i}$deadline < t$due{n} \
             : p{i}$deadline; TRUE : t$due{n}; esac);",
            n + 1
        );
    }
    emit!(
        r.defines,
        "  t$delta := (case sched = time & t$delayed_any : t$due{}; TRUE : {}; esac);",
        parkable.len(),
        m.time_const(0)
    );

    for i in parkable {
        // Rule Time, first half: the countdown loses `delta`. Only a parkable
        // process gets the arm — for anything else this would be live word
        // arithmetic over a deadline pinned at 0.
        r.arm(
            Slot::Deadline(i),
            Prio::Rule,
            &format!("sched = time & p{i}$flag = delayed"),
            &format!("p{i}$deadline - t$delta"),
        );
        // Rule Time, second half: the ones that reach zero wake. Tested
        // against `delta` before the subtraction rather than against the
        // post-state, so it needs no `next()` and reads like the absolute
        // rule's `p$deadline = t$new`.
        r.arm(
            Slot::StepFlag(i),
            Prio::Rule,
            &format!("sched = time & p{i}$flag = delayed & p{i}$deadline = t$delta"),
            "ready",
        );
    }
}
