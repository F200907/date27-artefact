//! `EXT(zero-delay)`: the `#0` rule paper §Discussion, "Zero-delays" asks for.
//!
//! Not fully additive. The rule itself is — one `sched` value, one wake arm,
//! one eligibility premise, all below — but the same passage also strengthens
//! rule NBA's and rule Time's premises with `!zero_delay_due`, and those two
//! conjuncts sit inside the guards `rules.rs` writes, marked `EXT(zero-delay)`
//! there. This module owns the name they read.
//!
//! The wake is `wake(t, σ)`: the same wake rule Time performs, at `t` rather
//! than at `t'`, so a `#0` process runs again in the same simulation instant.

use super::super::*;

pub(crate) fn zero_delay(m: &Model, r: &mut Relation) {
    // A `#0` process is due right now.
    let due = any_of(
        &(0..m.procs.len())
            .map(|i| {
                format!(
                    "(p{i}$flag = delayed & {})",
                    m.deadline_due_now(&format!("p{i}$deadline"))
                )
            })
            .collect::<Vec<_>>(),
    );
    emit!(r.defines, "  zero_delay_due := {due};");
    for (i, p) in m.procs.iter().enumerate() {
        // A continuous assignment is never `delayed`.
        if p.cont.is_some() {
            continue;
        }
        r.arm(
            Slot::StepFlag(i),
            Prio::Rule,
            &format!(
                "sched = zero_delay & p{i}$flag = delayed & {}",
                m.deadline_due_now(&format!("p{i}$deadline"))
            ),
            "ready",
        );
    }
    r.gate(
        Slot::Eligible,
        "(sched = zero_delay -> (!any_ready & zero_delay_due))",
    );
}
