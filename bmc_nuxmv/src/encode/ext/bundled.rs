//! `EXT(bundled)`: `( bundled ... )` sets, i.e. rule ContAssign'. Sanctioned by
//! paper ¶Bundled and Atomic Sets.
//!
//! **Not additive**, and this is the one extension whose seam is a substitution
//! rather than an extra arm. A set is one `sched` value (`b0`, `b1`, …) for the
//! whole set and none for its members, so rule ContAssign' *is* rule ContAssign
//! with [`Model::sched_of`] in place of `p{i}` — every member's write lands
//! under one shared guard, and every member goes `wait_update` together. What
//! this module adds on top is only the set's own eligibility premise.
//!
//! Two other bundled-specific pieces live where their non-bundled twin does,
//! each marked `EXT(bundled)`:
//!
//! * the `b{b}` values in `Model::sched_values`, which is the `VAR` declaration;
//! * the set's entry in `Model::order`, where a bundle is one action at its
//!   members' minimum index — its internal order is not a schedule choice.
//!
//! The rule's chain is order-dependent, so `Model::build` refuses a set whose
//! members drive one variable or read each other's targets: those are the
//! paper's own well-definedness conditions on `Bundled`, and they are what make
//! the simultaneous encoding here equal to the rule's `σ0 -> … -> σn` chain over
//! an enumeration of the set.

use super::super::*;

impl Model<'_> {
    /// The `sched` value that fires process `i`. A `( bundled ... )` member has
    /// none of its own: the set is its only firing route, or the encoding would
    /// admit a schedule moving one member of a set that rule ContAssign' fires
    /// as a whole.
    pub(crate) fn sched_of(&self, i: usize) -> String {
        match self.procs[i].bundle {
            Some(b) => format!("b{b}"),
            None => format!("p{i}"),
        }
    }

    /// Whether this design carries a `( bundled ... )` set at all.
    pub(crate) fn has_bundles(&self) -> bool {
        !self.bundles.is_empty()
    }
}

pub(crate) fn bundled(m: &Model, r: &mut Relation) {
    // Rule ContAssign': the set is eligible when any member is ready.
    for (b, members) in m.bundles.iter().enumerate() {
        let ready = any_of(
            &members
                .iter()
                .map(|i| format!("(p{i}$flag = ready)"))
                .collect::<Vec<_>>(),
        );
        r.gate(Slot::Eligible, &format!("(sched = b{b} -> {ready})"));
    }
}
