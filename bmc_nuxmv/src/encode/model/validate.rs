//! Well-formedness of the two scheduling-restriction trailers. A checker, not
//! an encoder: every path here either accepts the trailer or refuses the design
//! with a reason, and nothing below emits a line of SMV.
//!
//! `( atomic ... )` and `( bundled ... )` are sets the paper *adds* to a design
//! (¶Bundled and Atomic Sets), and both come with conditions for the rule that
//! reads them to be well defined. Those conditions are refusals here rather
//! than approximations in `ext/atomic.rs` and `ext/bundled.rs`, which is what
//! lets both emitters assume their input is encodable:
//!
//! | refused | why the rule needs it |
//! |---|---|
//! | a set naming no block, an empty set, a repeated or out-of-range position | `Atomic_l` is a set of this body's positions |
//! | non-consecutive positions | `Atomic_l`'s elements are consecutive runs |
//! | two sets of one label that overlap | the sets are pairwise disjoint, so membership is unambiguous per position |
//! | a run that cannot terminate | rule Always' has no successor state for that firing |
//! | a chain past the budget | a size refusal, [`EncodeError::TooLarge`], not a faithfulness one |
//! | `( atomic ... )` on a continuous assignment | it has no statement positions; simultaneous `assign`s are `Bundled` |
//! | `( bundled ... )` on a procedural block | `Bundled ⊆ 2^ContAssgn`; simultaneous positions are `Atomic` |
//! | a block in two bundles | the sets partition the continuous assignments, so a block has one firing route |
//! | two members driving one variable | the rule fires them together, so the outcome would depend on their order |
//! | a member reading another member's target | the set does not fix the enumeration rule ContAssign' threads its members through |

use super::super::*;

// EXT(atomic) — this whole function. `Atomic_l` is a set the paper adds to a
// design, so a design without the trailer runs the core rule Always and skips
// all of it.
/// Resolve and validate every `( atomic ... )` set against the flattened body
/// it names, then derive the firing positions, the in-run graph and the written
/// set each emitter reads.
pub(crate) fn resolve_atomics(
    design: &Design,
    procs: &mut [ProcInfo<'_>],
    budget: usize,
) -> Result<(), EncodeError> {
    // EXT(atomic) — this loop and the two after it. `Atomic_l` is a set the
    // paper adds to a design, so a design without the trailer runs the core
    // rule Always and skips all three.
    //
    // Resolve and validate every `( atomic ... )` set against the
    // flattened body it names.
    for set in &design.atomics {
        let idx = design
            .blocks
            .iter()
            .position(|b| block_label(b) == &set.label)
            .ok_or_else(|| {
                EncodeError::Unsupported(format!(
                    "( atomic {} ... ) names no block in this design",
                    label_str(&set.label)
                ))
            })?;
        if matches!(design.blocks[idx], Block::ContAssign { .. }) {
            return Err(EncodeError::Unsupported(format!(
                "( atomic {} ... ) targets a continuous assignment, which has no \
                 statement positions to be atomic over; simultaneous `assign` \
                 blocks are `( bundled ... )`, not `Atomic`",
                label_str(&set.label)
            )));
        }
        if set.positions.is_empty() {
            return Err(EncodeError::Unsupported(format!(
                "( atomic {} ) has an empty position set",
                label_str(&set.label)
            )));
        }

        let mut positions = BTreeSet::new();
        for &p in &set.positions {
            if !positions.insert(p) {
                return Err(EncodeError::Unsupported(format!(
                    "( atomic {} ... ) repeats position {p}",
                    label_str(&set.label)
                )));
            }
        }

        let body_len = procs[idx].body.len();
        for &p in &positions {
            if p == 0 || p > body_len {
                return Err(EncodeError::Unsupported(format!(
                    "( atomic {} ... ) position {p} is out of range: the flattened \
                     body of this process has {body_len} position(s)",
                    label_str(&set.label)
                )));
            }
        }

        // `Atomic_l` sets are consecutive runs of positions.
        let min = *positions.iter().next().expect("non-empty, checked above");
        let max = *positions
            .iter()
            .next_back()
            .expect("non-empty, checked above");
        if max - min + 1 != positions.len() {
            return Err(EncodeError::Unsupported(format!(
                "( atomic {} ... ) positions {:?} are not consecutive",
                label_str(&set.label),
                positions
            )));
        }

        // Two sets of the same label must be pairwise disjoint. `idx` is
        // unique per label (the lookup above), so any set already
        // recorded for this process came from an equal label.
        if procs[idx]
            .atomic
            .iter()
            .any(|existing| !existing.positions.is_disjoint(&positions))
        {
            return Err(EncodeError::Unsupported(format!(
                "( atomic {} ... ) overlaps another atomic set already declared \
                 for this label",
                label_str(&set.label)
            )));
        }

        let stages = atomic_stage_bound(&procs[idx].body, &positions).map_err(|cycle| {
            EncodeError::Unsupported(format!(
                "( atomic {} ... ) does not terminate: step*_{{l,A}} loops forever \
                 inside a single transition through position(s) {cycle:?}: rule \
                 Always' has no successor state for this firing",
                label_str(&set.label)
            ))
        })?;
        procs[idx].atomic.push(AtomicRun { positions, stages });
    }

    // EXT(atomic)
    // Firing positions and the in-run graph over what they reach, once
    // every set of a process is known: a run can end inside a sibling set,
    // so its firing positions are not a per-set property. The per-run
    // depth is re-derived from the same reachability and only reported.
    for p in procs.iter_mut() {
        if p.atomic.is_empty() {
            continue;
        }
        let all = p.atomic_positions();
        let sets: Vec<BTreeSet<usize>> = p.atomic.iter().map(|r| r.positions.clone()).collect();
        let entries = atomic_entry_positions(&p.body, &all, &sets);
        for (run, positions) in p.atomic.iter_mut().zip(&sets) {
            let own: BTreeSet<usize> = entries.intersection(positions).copied().collect();
            let one = std::slice::from_ref(positions);
            run.stages = atomic_stage_reach(&p.body, &own, one).len();
        }
        p.atomic_writes = Rc::new(atomic_writes_of(&p.body, &all));
        let rails = p.atomic_writes.rails_per_stage();
        // The budget bounds the analysis as well as the encode: past it
        // the chain is refused either way. With the ceiling switched off
        // the analysis still stops at the default, so a refused design
        // still gets a lower bound out of `atomic_chain_sizes`.
        let cap = if budget == usize::MAX {
            DEFAULT_MAX_ATOMIC
        } else {
            budget
        };
        p.atomic_chain = atomic_chain_of(&p.body, &sets, &entries, rails, cap);
        p.atomic_entries = entries;
    }

    // EXT(atomic)
    // The composed chain is the one emitter whose output is superlinear
    // in its input, so it is the one that needs a budget: a body of tens
    // of thousands of unrolled positions encodes to a model no solver
    // could be handed.
    for (i, p) in procs.iter().enumerate() {
        if p.atomic.is_empty() {
            continue;
        }
        let rails = p.atomic_writes.rails_per_stage();
        let chain = &p.atomic_chain;
        let cost = atomic_chain_cost(chain, rails);
        if cost > budget {
            return Err(EncodeError::TooLarge(format!(
                "( atomic ... ) on process {i}: its composed \
                 transition spans {} position(s) that can stop at {} of them, \
                 over {rails} written rail(s), {}{cost} emitted define(s) \
                 and case arm(s), past the {budget} this encoder will spend \
                 (raise $BMC_MAX_ATOMIC to override). The usual cause is a \
                 loop `sv2vs` unrolled into thousands of positions; the same \
                 design without `--simulator-order` encodes without the \
                 chain",
                chain.len(),
                chain.exits,
                if chain.capped { "at least " } else { "about " },
            )));
        }
    }
    Ok(())
}

// EXT(bundled) — this whole function, including both interaction refusals,
// which are the paper's own well-definedness conditions on `Bundled`.
/// Resolve and validate every `( bundled ... )` set, returning each set as the
/// process indices of its members. Resolution mirrors [`resolve_atomics`]; the
/// two interaction checks are what make `ext::bundled`'s simultaneous encoding
/// equal to rule ContAssign''s `σ0 -> … -> σn` chain over an enumeration of the
/// set.
pub(crate) fn resolve_bundles<'a>(
    design: &'a Design,
    procs: &mut [ProcInfo<'a>],
) -> Result<Vec<Vec<usize>>, EncodeError> {
    // EXT(bundled) — this whole loop, including both interaction refusals,
    // which are the paper's own well-definedness conditions on `Bundled`.
    //
    // Resolve and validate every `( bundled ... )` set. Resolution mirrors
    // the atomic loop above; the two interaction checks after it are what
    // make the simultaneous encoding below equal to rule ContAssign''s
    // σ0 -> ... -> σn chain over an enumeration of the set.
    let mut bundles: Vec<Vec<usize>> = Vec::new();
    for set in &design.bundled {
        let b = bundles.len();
        let mut members: Vec<usize> = Vec::new();
        for label in set {
            let idx = design
                .blocks
                .iter()
                .position(|blk| block_label(blk) == label)
                .ok_or_else(|| {
                    EncodeError::Unsupported(format!(
                        "( bundled ... ) names no block with label {}",
                        label_str(label)
                    ))
                })?;
            if !matches!(design.blocks[idx], Block::ContAssign { .. }) {
                return Err(EncodeError::Unsupported(format!(
                    "( bundled ... ) names block {}, which is not a continuous \
                     assignment; `Bundled` is a subset of `2^ContAssgn`, and simultaneous \
                     statement positions are `( atomic ... )`",
                    label_str(label)
                )));
            }
            if procs[idx].bundle.is_some() {
                return Err(EncodeError::Unsupported(format!(
                    "block {} is in more than one ( bundled ... ) set: the sets \
                     partition the continuous assignments (paper ¶Bundled and \
                     Atomic Sets), so a block has exactly one firing route",
                    label_str(label)
                )));
            }
            procs[idx].bundle = Some(b);
            members.push(idx);
        }
        if members.is_empty() {
            return Err(EncodeError::Unsupported(
                "( bundled ) has no members".to_string(),
            ));
        }

        // Two members driving one variable would also collide in
        // `collect_writes`, where both writes carry the same guard and the
        // losing one would be dropped silently.
        let mut driven: BTreeMap<String, usize> = BTreeMap::new();
        let mut targets: Vec<BTreeSet<String>> = Vec::new();
        for &m in &members {
            let (lhs, _) = procs[m].cont.expect("ContAssign, checked above");
            let mut t = BTreeSet::new();
            lhs_targets(lhs, &mut t);
            for n in &t {
                if let Some(other) = driven.insert(n.clone(), m) {
                    return Err(EncodeError::Unsupported(format!(
                        "blocks {} and {} are in one ( bundled ... ) set and both \
                         drive `{n}`; the rule fires them together, so the set's \
                         outcome would depend on their order",
                        label_str(block_label(&design.blocks[other])),
                        label_str(block_label(&design.blocks[m])),
                    )));
                }
            }
            targets.push(t);
        }

        // A set does not fix the enumeration rule ContAssign' threads its
        // members through, so a member that reads another member's target
        // could tell two of them apart: refused. Reading one's own target
        // is fine, that is just `upd_v`'s self-wake.
        for (&m, own) in members.iter().zip(&targets) {
            for n in &procs[m].reads {
                if own.contains(n) {
                    continue;
                }
                if let Some(&other) = driven.get(n) {
                    return Err(EncodeError::Unsupported(format!(
                        "block {} reads `{n}`, which block {} drives in the same \
                         ( bundled ... ) set: rule ContAssign' chains its members' \
                         `upd`, so the result would depend on the order the set \
                         leaves free",
                        label_str(block_label(&design.blocks[m])),
                        label_str(block_label(&design.blocks[other])),
                    )));
                }
            }
        }
        bundles.push(members);
    }
    Ok(bundles)
}
