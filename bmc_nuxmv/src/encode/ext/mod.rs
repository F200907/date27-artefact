//! Everything the paper's core rules do not have: one module per name in the
//! `EXT(...)` table ([`crate::encode`]), each contributing arms to
//! [`Relation`](super::Relation) on top of what `rules.rs` already put there.
//!
//! Reading the core means deleting this directory. That is the point of the
//! split, and it holds for five of the seven modules outright — they only ever
//! *add*. The other two are woven into a rule and say so at their own top:
//!
//! | module | anchor | additive? |
//! |---|---|---|
//! | [`atomic`] | rule Always', paper ¶Bundled and Atomic Sets | yes — `Prio::Composed` arms over a `DEFINE` graph |
//! | [`bundled`] | rule ContAssign', paper ¶Bundled and Atomic Sets | no — [`Model::sched_of`](super::Model::sched_of) substitutes the firing value inside rule ContAssign |
//! | [`comb_start`] | paper ¶Combinational always before / LRM 9.2.2.2 | yes |
//! | [`zero_delay`] | paper §Discussion, "Zero-delays" | no — the added rule is additive, but its `!zero_delay_due` premise is a conjunct inside rule NBA's and rule Time's own guards |
//! | [`jump_to_deadline`] | paper ¶Time, closing remark | yes — replaces the printed `t + 1` arm, which `rule_time` then skips |
//! | [`relative_time`] | paper ¶Time, re-encoded | yes — replaces the whole of `rule_time`, which then emits nothing |
//! | [`finish`] | **beyond the paper** | yes |
//! | [`fuse_nba`] | **beyond the paper** — optimisation | yes, bar the `$step_*` layer `Relation::render` interposes |
//!
//! The two remaining `EXT(...)` names have no module: `EXT(words)` is all of
//! `rails.rs` and `lower.rs`, and `EXT(xz-split)` is per-site within them.

mod atomic;
mod bundled;
mod comb_start;
mod finish;
mod fuse_nba;
mod jump_to_deadline;
mod relative_time;
mod zero_delay;

pub(crate) use atomic::atomic;
pub(crate) use bundled::bundled;
pub(crate) use comb_start::comb_start;
pub(crate) use finish::finish;
pub(crate) use fuse_nba::fuse_nba;
pub(crate) use jump_to_deadline::jump_to_deadline;
pub(crate) use relative_time::relative_time;
pub(crate) use zero_delay::zero_delay;
