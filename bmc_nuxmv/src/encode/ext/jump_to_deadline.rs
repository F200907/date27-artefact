//! `EXT(jump-to-deadline)`: `t' = min{d : status(p) = delay_{i,d}}` instead of
//! `t + 1`. Paper ¶Time's closing remark sanctions this without writing it out,
//! so the fold below and its three traps are the tool's own; the rule the paper
//! *prints* is the `t + 1` in [`Model::rule_time`].
//!
//! Off by default ([`TimeRule::Increment`]). It does not weaken a `HOLDS`: the
//! states it elides are ones in which no rule but Time is enabled. `rule_time`
//! skips its own arm when this is on, so [`Slot::Time`] still carries exactly one.
//!
//! Emitted as a prefix fold rather than a nest of `min`s, so the text is O(|P|):
//!
//! ```smv
//! DEFINE t$due0 := 85;             -- the time bound, standing in for +∞
//! DEFINE t$due1 := (case p0$flag = delayed & p0$deadline < t$due0
//!                     : p0$deadline; TRUE : t$due0; esac);
//! DEFINE t$new  := (case sched = time & t$delayed_any : t$due1;
//!                   TRUE : t; esac);
//! ```
//!
//! Three traps in that fold:
//!
//! * Seed it with the time bound, not a wider `+∞`, or a deadline past the bound
//!   wins its comparison and `t` leaves its declared domain. So it still
//!   saturates: a process parked past the bound stays parked, and a design with
//!   no `delay` self-loops and reports `time advanced=no`.
//! * Guard it on `t$delayed_any`, or with nothing delayed the fold hands back the
//!   seed and races `t` past deadlines no event-wake has scheduled yet.
//! * No deadline is skipped only because `sched = time` already requires
//!   `!zero_delay_due`, so every pending deadline is strictly ahead of `t`.

use super::super::*;

pub(crate) fn jump_to_deadline(m: &Model, r: &mut Relation) {
    // Only a process that can park goes in the fold. Everything else
    // contributes a comparison that can never win but that nuXmv does not fold
    // away: live word arithmetic over a `p$deadline` pinned at 0. Not a
    // micro-optimisation — it cost `memassign.v` a 280 s timeout where it holds
    // in 1 s.
    let parkable: Vec<usize> = (0..m.procs.len())
        .filter(|&i| {
            m.procs[i]
                .body
                .iter()
                .any(|instr| matches!(instr, Instr::Delay { .. }))
        })
        .collect();
    let delayed = any_of(
        &parkable
            .iter()
            .map(|i| format!("(p{i}$flag = delayed)"))
            .collect::<Vec<_>>(),
    );
    emit!(r.defines, "  t$delayed_any := {delayed};");
    emit!(r.defines, "  t$due0 := {};", m.time_const(m.time_bound));
    for (n, i) in parkable.iter().enumerate() {
        emit!(
            r.defines,
            "  t$due{} := (case p{i}$flag = delayed & p{i}$deadline < t$due{n} \
             : p{i}$deadline; TRUE : t$due{n}; esac);",
            n + 1
        );
    }
    r.arm(
        Slot::Time,
        Prio::Rule,
        "sched = time & t$delayed_any",
        &format!("t$due{}", parkable.len()),
    );
}
