//! `EXT(finish)`: `$finish` halting. **Beyond the paper** — no passage
//! sanctions it, and a reader reconciling tool against theory should expect to
//! find none.
//!
//! `$finish` stops the simulation, not one process. It fires in exactly the
//! transition that executes a `( finish )`; from the next state on every process
//! sits in `finished` and `y` is empty, so no `sched = p_i`, `nba` or
//! `zero_delay` choice is eligible any more and rule Time is the only rule
//! left: `t` runs on, nothing else moves, and `a` can never be raised again.
//!
//! Two `Prio::Halt` arms carry that, and `Prio` is what makes them correct: a
//! halted process must never be rescheduled, so the arm has to outrank
//! `upd_v`'s wake, and a queued `<=` must never be applied, so it has to
//! outrank both rule NBA's flush and a `<=` in the halting transition itself.
//!
//! Departure within the departure: `finished` is a status the paper reserves for
//! procedural processes (§Discussion, Initial blocks), and this widens it to
//! continuous assignments too, so a `( finish )` anywhere stops them as well.

use super::super::*;

impl Model<'_> {
    /// Does any process contain a `( finish )`? When nothing can halt, the
    /// `finishing` gate is dead weight in every `case` it appears in, so it is
    /// not emitted at all — and then this whole module is inert.
    pub(crate) fn has_finish(&self) -> bool {
        self.procs
            .iter()
            .any(|p| p.body.iter().any(|i| matches!(i, Instr::Finish)))
    }
}

pub(crate) fn finish(m: &Model, r: &mut Relation) {
    // The `( finish )` sites `rules.rs` and `ext::atomic` collected.
    let sites = any_of(&r.guards(&Slot::Finish));
    emit!(r.defines, "  finishing := {sites};");
    for i in 0..m.procs.len() {
        r.arm(Slot::Flag(i), Prio::Halt, "finishing", "finished");
    }
    // The halt empties `y`: anything still queued when the simulation stops is
    // never applied.
    for (name, _) in &m.vars {
        if m.free.contains(name) {
            continue;
        }
        r.arm(
            Slot::NbaPending(name.clone()),
            Prio::Halt,
            "finishing",
            "FALSE",
        );
    }
}
