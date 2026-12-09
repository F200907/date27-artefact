//! `EXT(comb-start)`: the `always_comb` time-zero restriction, IEEE 1800-2023
//! clause 9.2.2.2. Sanctioned by paper ¶Combinational always before.
//!
//! Off by default ([`CombStart::Free`]), and when off this module emits nothing
//! at all: no `$started` ghost is declared, no `INVAR` conjunct is added, and the
//! model is byte-identical to one built without it.
//!
//! Orthogonal to [`SchedOrder`]: this restricts *which* processes may go first,
//! `<_σ` the order within whatever may go. The two can conflict, so
//! [`Model::order`] groups `always_comb` actions after the rest — source order
//! alone would let a low-labelled `always_comb` block a higher-labelled
//! `initial` that this constraint forbids it to precede, leaving a state with no
//! eligible action at all.

use super::super::*;

impl Model<'_> {
    /// The processes 9.2.2.2's "initial and always procedures" resolves to here,
    /// whether or not the constraint is switched on. `always_comb` is excluded
    /// even though §9.2.2 counts it as an always procedure — requiring every
    /// `always_comb` to have started before any may start is unsatisfiable.
    /// Continuous assignments are not procedures.
    fn procedures_needing_start(&self) -> Vec<usize> {
        (0..self.procs.len())
            .filter(|i| matches!(self.procs[*i].kind, ProcKind::Always | ProcKind::Initial))
            .collect()
    }

    /// Whether the start-order constraint is live: asked for, and with something
    /// on both sides of it. A design with no `always_comb`, or one with nothing
    /// for an `always_comb` to wait for, encodes byte-identically to the default.
    pub(crate) fn comb_ordered(&self) -> bool {
        self.comb_start != CombStart::Free
            && self.procs.iter().any(|p| p.kind == ProcKind::Comb)
            && !self.procedures_needing_start().is_empty()
    }

    /// The processes whose `p{i}$started` ghost this model actually carries:
    /// empty unless [`comb_ordered`](Self::comb_ordered).
    pub(crate) fn startup_procs(&self) -> Vec<usize> {
        match self.comb_ordered() {
            true => self.procedures_needing_start(),
            false => Vec::new(),
        }
    }
}

pub(crate) fn comb_start(m: &Model, r: &mut Relation) {
    // *Started* is a monotone ghost per procedural process, set the first time
    // the scheduler picks it. Exact where `pc = 1 & flag = ready` is not.
    let started = m
        .startup_procs()
        .iter()
        .map(|i| format!("p{i}$started"))
        .collect::<Vec<_>>()
        .join(" & ");
    emit!(r.defines, "  comb_may_start := ({started});");
    for (i, p) in m.procs.iter().enumerate() {
        if p.kind == ProcKind::Comb {
            r.gate(Slot::Eligible, &format!("(sched = p{i} -> comb_may_start)"));
        }
    }
    // Monotone: "started" is a fact about the past, never retracted. No
    // component of `σ` owns it, so it goes straight into the `ASSIGN`s.
    for i in m.startup_procs() {
        emit!(
            r.assigns,
            "  next(p{i}$started) := (p{i}$started | sched = {});",
            m.sched_of(i)
        );
    }
}
