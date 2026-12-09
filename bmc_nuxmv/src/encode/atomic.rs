//! Atomic-run analysis: which positions form a chain, and what it costs.
//!
//! Analysis only. The emitter that walks the chain this builds is
//! `ext/atomic.rs`, and the refusals that keep a set encodable are
//! `model/validate.rs`.
//!
//! EXT(atomic) — the whole module, and the one place in the encoder where the
//! extension does not interleave with the core: every item here exists to
//! resolve, bound or cost an `( atomic ... )` set, nothing outside this module
//! calls any of them except through that path, and a design with no such
//! trailer never enters it. Marked once here rather than ~60 times inside.
//! Sites carrying a *different* marker are still called out per site below.
//! The vocabulary is closed in [`super`].

use super::*;

/// The in-run successors of position `k` within an atomic set `positions`:
/// where `step*_{l,A}` can move to without leaving the run.
///
/// `Wait`/`Delay` contribute none even when their nominal successor is in
/// `positions` — they park the process, which ends the run. `Finish`
/// contributes none, it ends every run there is. A `Branch` contributes both
/// arms, except that [`const_branch_arm`] folds a closed condition here so
/// only the arm actually taken contributes. Anything else contributes its one
/// successor, dropped if it is `0` (end of body) or outside `positions`.
pub(crate) fn in_run_successors(
    body: &[Instr],
    k: usize,
    positions: &BTreeSet<usize>,
) -> Vec<usize> {
    match &body[k - 1] {
        // EXT(finish): the `Finish` arm only; the other two are core statuses.
        Instr::Wait { .. } | Instr::Delay { .. } | Instr::Finish => Vec::new(),
        Instr::Branch {
            cond,
            then_pc,
            else_pc,
        } => match const_branch_arm(cond) {
            Some(true) => vec![*then_pc],
            Some(false) => vec![*else_pc],
            None => vec![*then_pc, *else_pc],
        }
        .into_iter()
        .filter(|s| *s != 0 && positions.contains(s))
        .collect(),
        other => {
            let s = other.successor();
            if s != 0 && positions.contains(&s) {
                vec![s]
            } else {
                Vec::new()
            }
        }
    }
}

/// Every value `next(p$pc)` can take when the process fires at position `k`:
/// the unrestricted control flow, ignoring atomic sets entirely.
///
/// This must stay the union of what the two emitters that write `p$pc` can
/// produce: the per-position `step_pc` arms in [`Model::emit_relation`] and
/// the composed chain's own exit arms in [`Model::emit_atomic_chain`]. Both
/// send a `Wait`/`Delay` to its resume position (`successor`), leave a
/// terminator (`( finish )`, or the end of a body) sitting where it is, and
/// give a `Branch` both arms. [`atomic_entry_positions`] is only safe while
/// that correspondence holds, so a new `pc`-writing arm belongs here too.
pub(crate) fn pc_targets(body: &[Instr], k: usize) -> Vec<usize> {
    match &body[k - 1] {
        Instr::Branch {
            then_pc, else_pc, ..
        } => vec![*then_pc, *else_pc],
        // EXT(finish)
        Instr::Finish => vec![k],
        other => match other.successor() {
            0 => vec![k],
            s => vec![s],
        },
    }
}

/// The firing positions of a process's merged atomic sets: the positions
/// `p$pc` can actually rest on between transitions with a run still ahead of
/// it.
///
/// Every position in a set is a firing position as far as rule Always' is
/// concerned, and encoding it that way is correct, but it makes every position
/// of the run reachable from every other. Most of those starts cannot happen:
/// an atomic run is by construction not interruptible, so a position reached
/// only by continuing a run is passed through inside one transition and is
/// never a state the next transition begins in.
///
/// So the set starts as the whole of `atomic` and a position is removed only
/// when every way of arriving at it is an in-run continuation. Anything
/// unaccounted for keeps its place: a position wrongly kept costs model size,
/// a position wrongly dropped would silently skip a firing.
///
/// Kept regardless: position 1, where every process starts (`init`), and any
/// terminator, whose `pc` stays put and so is its own predecessor.
pub(crate) fn atomic_entry_positions(
    body: &[Instr],
    atomic: &BTreeSet<usize>,
    sets: &[BTreeSet<usize>],
) -> BTreeSet<usize> {
    if atomic.is_empty() {
        return BTreeSet::new();
    }
    // Reached from outside any run, or by a step that ends one.
    let mut entries = BTreeSet::new();
    if atomic.contains(&1) {
        entries.insert(1);
    }
    for k in 1..=body.len() {
        // Where a step from `k` continues the run rather than ending it.
        // Outside a set every successor ends one, vacuously.
        let stays: Vec<usize> = match run_containing(sets, k) {
            Some(positions) => in_run_successors(body, k, positions),
            None => Vec::new(),
        };
        for n in pc_targets(body, k) {
            if atomic.contains(&n) && !stays.contains(&n) {
                entries.insert(n);
            }
        }
    }
    entries
}

/// The positions reachable at each stage of the composed chain: level `0` is
/// `entries`, level `j+1` the in-run successors of level `j`, stopping at the
/// first empty level.
///
/// The result's length is the run's depth: the longest chain of `step_{l,i}`
/// applications it can take. Nothing unrolls to it; the emitted chain is
/// [`AtomicChain`], a graph over positions, and the levels are only counted.
/// `in_run_successors` is acyclic here (`atomic_stage_bound` refused a cycle
/// in `build` before this runs), so the iteration terminates.
///
/// That precondition is call ordering, not a property of this function. Since
/// native loops (`( while ... )`, `( dowhile ... )`, `( forever ... )`) can
/// hand the encoder a cyclic position graph, the level count is capped as a
/// backstop. On the acyclic graph this is only ever called with, the cap is
/// unreachable: a level chain longer than the body has positions would have to
/// repeat one.
pub(crate) fn atomic_stage_reach(
    body: &[Instr],
    entries: &BTreeSet<usize>,
    sets: &[BTreeSet<usize>],
) -> Vec<BTreeSet<usize>> {
    let mut levels: Vec<BTreeSet<usize>> = Vec::new();
    let mut level = entries.clone();
    while !level.is_empty() {
        if levels.len() > body.len() {
            debug_assert!(
                false,
                "atomic_stage_reach walked a cyclic in-run graph: \
                 atomic_stage_bound must refuse the cycle in Model::build first"
            );
            break;
        }
        let mut next = BTreeSet::new();
        for &k in &level {
            if let Some(positions) = run_containing(sets, k) {
                next.extend(in_run_successors(body, k, positions));
            }
        }
        levels.push(level);
        level = next;
    }
    levels
}

/// The set in `sets` containing `k`, if any. `Atomic_l`'s sets are pairwise
/// disjoint (checked in `build`), so at most one can.
pub(crate) fn run_containing(sets: &[BTreeSet<usize>], k: usize) -> Option<&BTreeSet<usize>> {
    sets.iter().find(|s| s.contains(&k))
}

/// Can the run always continue past `k`, whatever the state? Exactly the
/// positions [`AtomicChain`] gives no exit arm: every step out of them stays
/// inside the run, so the composed transition cannot end there.
///
/// The mirror of [`in_run_successors`], including its [`const_branch_arm`]
/// fold, so a `Branch` whose condition is closed is read the same way in
/// both. That is why the exit arms and the edge guards never disagree about
/// where a run stops.
pub(crate) fn run_always_continues(body: &[Instr], k: usize, positions: &BTreeSet<usize>) -> bool {
    match &body[k - 1] {
        // EXT(finish): the `Finish` arm only.
        Instr::Wait { .. } | Instr::Delay { .. } | Instr::Finish => false,
        Instr::Branch {
            cond,
            then_pc,
            else_pc,
        } => match const_branch_arm(cond) {
            Some(true) => positions.contains(then_pc),
            Some(false) => positions.contains(else_pc),
            None => positions.contains(then_pc) && positions.contains(else_pc),
        },
        other => {
            let s = other.successor();
            s != 0 && positions.contains(&s)
        }
    }
}

/// One process's composed atomic run as a graph over positions.
///
/// Indexing by position emits each position once. Naming each rail by its
/// reaching definition, SSA over the in-run DAG which [`atomic_stage_bound`]
/// has already refused a cycle in, emits a rail only where the run writes it
/// (`p{i}$q{k}$...`) or where two paths merge (`p{i}$m{k}$...`, a phi), so an
/// identity rail, a stage restating a name nothing touched since the last
/// write, stops existing rather than being skipped.
///
/// Dense indices throughout: `pos[d]` is a position, `idx[k]` its index. The
/// dominator arrays carry one extra node, [`root`](Self::root), the virtual
/// entry every firing position hangs off.
#[derive(Debug, Default)]
pub struct AtomicChain {
    /// Dense index -> position, ascending. Only positions a run can reach.
    pub(crate) pos: Vec<usize>,
    pub(crate) succ: Vec<Vec<usize>>,
    pub(crate) pred: Vec<Vec<usize>>,
    /// Is this a firing position, one `p$pc` can rest on with a run still
    /// ahead of it? See [`atomic_entry_positions`].
    pub(crate) entry: Vec<bool>,
    /// Can the run stop right after this position?
    pub(crate) exit: Vec<bool>,
    /// Reverse postorder from [`root`](Self::root): a topological order, and
    /// what makes one dominator pass enough on a DAG.
    pub(crate) rpo: Vec<usize>,
    /// Dominator-tree children, over `pos.len() + 1` nodes whose last is the
    /// virtual root. The order [`emit_atomic_chain`](Model::emit_atomic_chain)
    /// renames in.
    pub(crate) kids: Vec<Vec<usize>>,
    /// phi sites: dense index -> the names merged there, per rail half.
    pub(crate) phi_imm: BTreeMap<usize, BTreeSet<String>>,
    pub(crate) phi_nba: BTreeMap<usize, BTreeSet<String>>,
    /// In-run edges: the arms every `live` define adds up to.
    pub(crate) edges: usize,
    /// Rails written across every position: two per blocking target, three
    /// per queued one. One define each.
    pub(crate) def_rails: usize,
    /// phi defines and their arms, or the analysis cap if the in-run graph's
    /// dominance frontier was too big to finish counting, see `capped`.
    pub(crate) phi_rails: usize,
    /// Positions the composed transition can stop at.
    pub(crate) exits: usize,
    /// Was the analysis stopped short of a complete answer?
    ///
    /// The terms above are exact and cheap; the phi sites are not. On a body
    /// `sv2vs` unrolled into hundreds of thousands of positions, each of which
    /// both starts a run and continues one, the dominance frontier is
    /// quadratic in the body (`array4.v`'s is ~10^10 pairs) and computing it
    /// takes longer than the encode it was meant to forestall. So the cheap
    /// terms are checked against the budget first, and the frontier walk
    /// carries its own step limit.
    ///
    /// A capped chain is always refused, whatever `$BMC_MAX_ATOMIC` says,
    /// because what it holds is not a chain: emitting it would drop the phis
    /// it never placed, and a dropped phi is a read resolving to a definition
    /// the taken path did not make.
    pub(crate) capped: bool,
}

impl AtomicChain {
    /// The virtual entry node: dominates every position, and stands for "the
    /// state the transition began in", which is where a name with no reaching
    /// definition resolves to the base rail.
    pub(crate) fn root(&self) -> usize {
        self.pos.len()
    }

    pub(crate) fn len(&self) -> usize {
        self.pos.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.pos.is_empty()
    }
}

/// Build the positional chain of one process: reachable positions, the in-run
/// DAG over them, its dominator tree, and the phi sites minimal SSA needs.
///
/// Every walk here is iterative. `sv2vs` unrolls loops, so the graph's depth
/// is the design's to choose (the corpus already has a 458,763-position
/// block), and a recursive walk over it aborts rather than reaching the size
/// refusal that was on its way.
pub(crate) fn atomic_chain_of(
    body: &[Instr],
    sets: &[BTreeSet<usize>],
    entries: &BTreeSet<usize>,
    rails: usize,
    cap: usize,
) -> AtomicChain {
    if entries.is_empty() {
        return AtomicChain::default();
    }

    // Reachable positions: the entries and everything an in-run step reaches.
    // The union of what `atomic_stage_reach` levels, without the levels.
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    let mut stack: Vec<usize> = entries.iter().copied().collect();
    while let Some(k) = stack.pop() {
        if !seen.insert(k) {
            continue;
        }
        if let Some(p) = run_containing(sets, k) {
            stack.extend(in_run_successors(body, k, p));
        }
    }

    let pos: Vec<usize> = seen.into_iter().collect();
    let n = pos.len();
    let root = n;
    let mut idx = vec![usize::MAX; body.len() + 1];
    for (d, &k) in pos.iter().enumerate() {
        idx[k] = d;
    }

    let mut succ = vec![Vec::new(); n];
    let mut pred = vec![Vec::new(); n];
    let mut entry = vec![false; n];
    let mut exit = vec![false; n];
    let mut edges = 0usize;
    let mut def_rails = 0usize;
    let mut defs_imm: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut defs_nba: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (d, &k) in pos.iter().enumerate() {
        entry[d] = entries.contains(&k);
        match run_containing(sets, k) {
            Some(p) => {
                // Deduplicated: a `Branch` whose arms name the same position
                // is one edge, taken unconditionally, not two.
                let mut seen_succ = BTreeSet::new();
                for s in in_run_successors(body, k, p) {
                    if !seen_succ.insert(s) {
                        continue;
                    }
                    let t = idx[s];
                    succ[d].push(t);
                    pred[t].push(d);
                    edges += 1;
                }
                exit[d] = !run_always_continues(body, k, p);
            }
            // Outside every set: it fires and stops, nothing continues.
            None => exit[d] = true,
        }
        let (lhs, half, per) = match &body[k - 1] {
            Instr::Blocking { lhs, .. } => (lhs, &mut defs_imm, 2),
            Instr::NonBlocking { lhs, .. } => (lhs, &mut defs_nba, 3),
            _ => continue,
        };
        let mut names = BTreeSet::new();
        target_names(lhs, &mut names);
        for name in &names {
            half.entry(mangle(name)).or_default().push(d);
        }
        def_rails += per * names.len();
    }

    // Everything above is exact and O(positions + edges); everything below is
    // not. Check the budget against what is already known before spending the
    // dominance frontier on a chain that cannot come in under it.
    let exits = exit.iter().filter(|e| **e).count();
    let settled = |phi_rails, capped| AtomicChain {
        pos: pos.clone(),
        succ: succ.clone(),
        pred: pred.clone(),
        entry: entry.clone(),
        exit: exit.clone(),
        edges,
        def_rails,
        phi_rails,
        exits,
        capped,
        ..AtomicChain::default()
    };
    if chain_cost(n, edges, def_rails, 0, exits, rails) > cap {
        return settled(0, true);
    }

    // Reverse postorder from the virtual root, whose successors are the
    // firing positions. On a DAG this is a topological order.
    enum Walk {
        Enter(usize),
        Exit(usize),
    }
    let mut post: Vec<usize> = Vec::with_capacity(n);
    let mut opened = vec![false; n];
    let mut work: Vec<Walk> = pos
        .iter()
        .enumerate()
        .filter(|(d, _)| entry[*d])
        .map(|(d, _)| Walk::Enter(d))
        .collect();
    while let Some(w) = work.pop() {
        match w {
            Walk::Enter(v) => {
                if opened[v] {
                    continue;
                }
                opened[v] = true;
                work.push(Walk::Exit(v));
                for &c in succ[v].iter().rev() {
                    if !opened[c] {
                        work.push(Walk::Enter(c));
                    }
                }
            }
            Walk::Exit(v) => post.push(v),
        }
    }
    let rpo: Vec<usize> = post.into_iter().rev().collect();
    // `rpo` numbers the root 0 and shifts the rest, so `intersect` can compare
    // a position against the root without a special case.
    let mut num = vec![0usize; n + 1];
    for (i, &v) in rpo.iter().enumerate() {
        num[v] = i + 1;
    }

    // Immediate dominators, Cooper/Harvey/Kennedy. One pass: every
    // predecessor of a node precedes it in reverse postorder on a DAG, so no
    // `idom` this reads is still provisional.
    let mut idom = vec![usize::MAX; n + 1];
    idom[root] = root;
    let intersect = |mut a: usize, mut b: usize, idom: &[usize]| {
        while a != b {
            while num[a] > num[b] {
                a = idom[a];
            }
            while num[b] > num[a] {
                b = idom[b];
            }
        }
        a
    };
    for &v in &rpo {
        let mut best: Option<usize> = if entry[v] { Some(root) } else { None };
        for &j in &pred[v] {
            if idom[j] == usize::MAX {
                continue;
            }
            best = Some(match best {
                None => j,
                Some(cur) => intersect(cur, j, &idom),
            });
        }
        idom[v] = best.unwrap_or(root);
    }
    let mut kids = vec![Vec::new(); n + 1];
    for &v in &rpo {
        kids[idom[v]].push(v);
    }

    // Dominance frontiers, Cytron. A position with one way in has none, so a
    // straight-line body does no work here and gets no phi at all.
    //
    // The walk carries a step limit because the frontier can be quadratic in
    // the body: `array4.v` is a 458,763-position chain on which 65,539
    // positions both start a run and continue one, and each of those walks its
    // whole dominator chain. The cheap check above already refuses that file,
    // and this is the backstop for a shape that slips past it: a refusal,
    // never a partial answer, because a phi never placed is a read resolving
    // to a definition the taken path did not make.
    let mut steps = 0usize;
    let step_limit = MAX_FRONTIER_STEPS;
    let mut df: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
    for v in 0..n {
        let ways = pred[v].len() + usize::from(entry[v]);
        if ways < 2 {
            continue;
        }
        for &j in &pred[v] {
            let mut r = j;
            while r != idom[v] && r != root {
                df[r].insert(v);
                r = idom[r];
                steps += 1;
                if steps > step_limit {
                    return settled(cap, true);
                }
            }
        }
    }

    // phi placement, per rail half: a name merges where a path that wrote it
    // meets one that did not, iterated.
    let mut phi_imm: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    let mut phi_nba: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    let mut phi_rails = 0usize;
    for (defs, phis, per) in [
        (&defs_imm, &mut phi_imm, 2usize),
        (&defs_nba, &mut phi_nba, 3usize),
    ] {
        for (name, sites) in defs {
            let mut queued: BTreeSet<usize> = sites.iter().copied().collect();
            let mut work: Vec<usize> = sites.clone();
            let mut placed: BTreeSet<usize> = BTreeSet::new();
            while let Some(x) = work.pop() {
                for &y in &df[x] {
                    if !placed.insert(y) {
                        continue;
                    }
                    phis.entry(y).or_default().insert(name.clone());
                    phi_rails += per * (1 + pred[y].len());
                    if phi_rails > cap {
                        return settled(cap, true);
                    }
                    if queued.insert(y) {
                        work.push(y);
                    }
                }
            }
        }
    }

    AtomicChain {
        rpo,
        kids,
        phi_imm,
        phi_nba,
        ..settled(phi_rails, false)
    }
}

/// What [`emit_atomic_chain`](Model::emit_atomic_chain) will emit, counted
/// before emitting it: a `live` define per position and an arm per in-run
/// edge, a define per rail the run writes, the phi defines and their arms,
/// and the merge over the positions the run can stop at, which is the only
/// term still multiplied by the whole written-rail count, because the
/// transition's result is one name per rail however many places produced it.
///
/// An estimate of lines and arms, not of bytes: an arm carries a lowered
/// right-hand side whose size is its own business. Every term is fixed by the
/// graph alone, so the budget is decided before a character is emitted.
pub(crate) fn atomic_chain_cost(chain: &AtomicChain, rails: usize) -> usize {
    chain_cost(
        chain.len(),
        chain.edges,
        chain.def_rails,
        chain.phi_rails,
        chain.exits,
        rails,
    )
}

/// [`atomic_chain_cost`] over loose terms, so [`atomic_chain_of`] can price
/// what it knows before computing what it does not.
pub(crate) fn chain_cost(
    positions: usize,
    edges: usize,
    def_rails: usize,
    phi_rails: usize,
    exits: usize,
    rails: usize,
) -> usize {
    positions
        .saturating_add(edges)
        .saturating_add(def_rails)
        .saturating_add(phi_rails)
        .saturating_add(exits.saturating_mul(rails.saturating_add(7)))
}

/// The size of one process's composed atomic chain, as
/// [`atomic_chain_sizes`] reports it. Every field is a term of
/// [`atomic_chain_cost`] except `stages`, which is reported because it is the
/// run's depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtomicChainSize {
    /// Index into the design's blocks.
    pub proc: usize,
    /// `step_{l,i}` applications the longest run takes.
    pub stages: usize,
    /// Distinct positions a run can reach: one `live` define each.
    pub positions: usize,
    /// In-run edges: the arms those defines add up to.
    pub edges: usize,
    /// Rails written across every position, two per blocking target and three
    /// per queued one: one define each.
    pub def_rails: usize,
    /// phi defines and arms, where two in-run paths merge a name.
    pub phi_rails: usize,
    /// Positions the composed transition can stop at, each contributing an
    /// arm to every rail of the merged result.
    pub exits: usize,
    /// Rails the run can write at all: two per name it assigns immediately,
    /// three per name it queues. The width of the exit merge.
    pub rails: usize,
    /// [`atomic_chain_cost`] of the above, against [`DEFAULT_MAX_ATOMIC`].
    pub cost: usize,
    /// Did the analysis stop short? Then `phi_rails` is the cap it stopped at
    /// rather than a count, `cost` is a lower bound, and the chain cannot be
    /// encoded at any budget.
    pub capped: bool,
}

/// What each `( atomic ... )`-carrying process would cost to encode, measured
/// without emitting the model and without the ceiling, so a design the encoder
/// refuses can still be sized up.
pub fn atomic_chain_sizes(design: &Design) -> Result<Vec<AtomicChainSize>, EncodeError> {
    let model = Model::build_within(design, EncodeOptions::default(), usize::MAX)?;
    Ok(model
        .procs
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.atomic.is_empty())
        .map(|(proc, p)| {
            let rails = p.atomic_writes.rails_per_stage();
            let c = &p.atomic_chain;
            AtomicChainSize {
                proc,
                stages: p.atomic.iter().map(|r| r.stages).max().unwrap_or(0),
                positions: c.len(),
                edges: c.edges,
                def_rails: c.def_rails,
                phi_rails: c.phi_rails,
                exits: c.exits,
                rails,
                cost: atomic_chain_cost(c, rails),
                capped: c.capped,
            }
        })
        .collect())
}

/// How far [`atomic_chain_of`] will walk the in-run graph's dominance
/// frontier before giving up on the chain entirely.
///
/// A work limit, in the currency of frontier pairs rather than emitted
/// defines, so a separate number from [`DEFAULT_MAX_ATOMIC`]. The two answer
/// different questions: the budget asks how big a model this encoder will
/// build, this asks how long it will spend deciding. It exists because the
/// frontier can be quadratic in the body where the cost model is not, see
/// [`AtomicChain::capped`].
///
/// Measured over the 1110-file corpus: the largest frontier belonging to a
/// chain that still encodes is `array7.v`'s, at 42.4 M steps (about 7 s), and
/// the next largest is `signed8.v` at 16.3 k. The pathological case,
/// `array4.v`, never reaches the walk at all: its exit merge alone is 8.6e9,
/// so the cheap check refuses it in 1.5 s. This sits 4.7x above the one real
/// file that needs the room.
pub(crate) const MAX_FRONTIER_STEPS: usize = 200_000_000;

/// Default ceiling for [`atomic_chain_cost`], comfortably above every design
/// in the artefact's case study.
///
/// Calibrated over the 644 corpus files that carry an `( atomic ... )` set,
/// sized with `--simulator-order`:
///
/// | cost | files |
/// |---|---:|
/// | < 1k | 602 |
/// | 1k-10k | 27 |
/// | 10k-100k | 9 |
/// | 100k-1M | 1 |
/// | 1M-2M | 2 |
/// | >= 2M | 3 |
///
/// The largest file under it is `array7.v` at 1,365,041, the smallest over is
/// `pr1695309.v` at >=2,277,931, and this sits in that 1.67x gap.
///
/// What the ceiling bounds is emitted defines and case arms, not bytes: bytes
/// per unit of cost are shape-dependent, measured at 38 (`signed8.v`) to 163
/// (`array7.v`), so the same ceiling admits a 13 MB model and a 222 MB one.
/// 222 MB is `array7.v`, the largest chain that encodes, and it takes 13 s to
/// emit.
///
/// Raising it past `pr1695309.v` does not buy a verdict, measured:
///
/// | budget | encode | nuXmv at `k = 10` |
/// |---|---|---|
/// | 2,000,000 (this) | refused | — |
/// | 3,000,000 | 2 s, 86 MB, 391,411 lines | SIGSEGV in 11 s |
/// | no chain (`preemptive`) | — | `TIMEOUT` at 54 s |
///
/// The crash is a stack overflow in nuXmv's own front end, not a budget: it
/// dies at ~433 MB RSS having printed only its banner, so it never reaches
/// the prompt, and with no `Out of memory` line to read it lands on
/// `SOLVER-FAIL` rather than `MEM-OUT`. Raising the 8 MB stack past it trades
/// the crash for an unbounded blowup, not for an answer.
///
/// The ceiling is not what blocks that file either: with no `( atomic )` set
/// at all there is no chain, and nuXmv still reaches no verdict. Its
/// `$display("PASSED")` sits behind 65,025 `delay`s against a ladder that
/// stops at `k = 200`, so the banner is unreachable at every budget and
/// `VACUOUS` is the best outcome the design admits.
pub const DEFAULT_MAX_ATOMIC: usize = 2_000_000;

/// The chain budget: `$BMC_MAX_ATOMIC`, or [`DEFAULT_MAX_ATOMIC`]. `0` turns
/// the ceiling off, for measuring what a refused design would have cost, but
/// not the analysis cap that keeps [`atomic_chain_of`] from walking a
/// quadratic dominance frontier, which no setting switches off.
pub(crate) fn atomic_chain_budget() -> usize {
    match std::env::var("BMC_MAX_ATOMIC").ok().as_deref() {
        None => DEFAULT_MAX_ATOMIC,
        Some(raw) => match raw.trim().parse::<usize>() {
            Ok(0) => usize::MAX,
            Ok(n) => n,
            // Loud, not silent, exactly as `$BMC_TIMEOUT` is.
            Err(_) => {
                eprintln!(
                    "vs_bmc: $BMC_MAX_ATOMIC is not a number: {raw:?}; \
                     using {DEFAULT_MAX_ATOMIC}"
                );
                DEFAULT_MAX_ATOMIC
            }
        },
    }
}

/// The stage bound of an atomic run `A` over a flattened `body`: the longest
/// path (counted in nodes) through the in-run successor graph induced by `A`
/// (see [`in_run_successors`]), the number of `step_{l,i}` applications a
/// composed transition must unroll for this set.
///
/// `Err` means that graph has a cycle, so `step*_{l,A}` does not terminate
/// inside a single transition — `always begin x = ~x; end` with `A` covering
/// the whole body. Rule Always' has no `σ'` for such a firing, exactly as a
/// zero-delay loop hangs a real simulator, so it is refused rather than
/// papered over. The `Err` payload is the cycle's positions, in run order, for
/// the diagnostic.
pub(crate) fn atomic_stage_bound(
    body: &[Instr],
    positions: &BTreeSet<usize>,
) -> Result<usize, Vec<usize>> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Mark {
        InProgress,
        Done,
    }
    // An explicit DFS rather than a recursive one: `positions` is as long as
    // the flattened body, and `sv2vs` unrolls loops, so the recursion depth is
    // the design's to choose. The corpus already contains a 458763-position
    // block (`array4.v`), which overflowed the stack here: a crash instead of
    // the refusal the size ceiling below would otherwise have reported.
    enum Step {
        /// Visit `k`, or report the cycle if it is already on the path.
        Enter(usize),
        /// Every successor of `k` is `Done`; take the longest and pop `k`.
        Exit(usize),
    }

    let mut mark: BTreeMap<usize, Mark> = BTreeMap::new();
    let mut longest: BTreeMap<usize, usize> = BTreeMap::new();
    // The in-progress chain, and so the `Err` payload's source.
    let mut path: Vec<usize> = Vec::new();
    let mut work: Vec<Step> = Vec::new();

    for &root in positions {
        if mark.get(&root) == Some(&Mark::Done) {
            continue;
        }
        work.push(Step::Enter(root));
        while let Some(step) = work.pop() {
            match step {
                Step::Enter(k) => match mark.get(&k) {
                    Some(Mark::Done) => {}
                    Some(Mark::InProgress) => {
                        let from = path
                            .iter()
                            .position(|&x| x == k)
                            .expect("an in-progress node is always still on the path");
                        return Err(path[from..].to_vec());
                    }
                    None => {
                        mark.insert(k, Mark::InProgress);
                        path.push(k);
                        work.push(Step::Exit(k));
                        for succ in in_run_successors(body, k, positions) {
                            work.push(Step::Enter(succ));
                        }
                    }
                },
                Step::Exit(k) => {
                    let best = in_run_successors(body, k, positions)
                        .into_iter()
                        .map(|succ| 1 + longest[&succ])
                        .max()
                        .unwrap_or(1);
                    path.pop();
                    mark.insert(k, Mark::Done);
                    longest.insert(k, best);
                }
            }
        }
    }
    Ok(positions.iter().map(|k| longest[k]).max().unwrap_or(0))
}
