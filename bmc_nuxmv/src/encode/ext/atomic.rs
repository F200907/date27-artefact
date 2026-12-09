//! `EXT(atomic)`: `( atomic ... )` sets, i.e. rule Always'. Sanctioned by
//! paper ¶Bundled and Atomic Sets.
//!
//! Additive. An `( atomic ... )` set is a *composed transition*, not a
//! constraint on `sched`: [`Model::emit_atomic_chain`] unrolls `step*_{l,A}` as
//! a `DEFINE` graph over the run's positions, so the encoding adds no ghost
//! state at all, and [`atomic`] then puts one `Prio::Composed` arm per component
//! of `σ(p)` in front of the per-position arms `rules.rs` wrote. `Prio` is what
//! makes that correct: both arms match when the firing position is in a set, and
//! the run's merged result is the one that must win.
//!
//! `x` and `y` are the exception — there the composed arm is `Prio::Rule`,
//! because rule Always *omits* the positions inside a set rather than being
//! overridden on them ([`Model::rule_always`] skips them), so the two are
//! disjoint and neither outranks the other.
//!
//! This file is the emitter. The in-run graph it walks — dominator tree, φ
//! placement, exit set, budget — is `encode/atomic.rs`, and the validation that
//! refuses an unencodable set is `Model::build`.
//!
//! `sv2vs --simulator-order` produces the sets; `tests/e2e.rs` cross-checks them
//! against [`Model::flatten`].

use super::super::*;

impl Model<'_> {
    /// The guard on the in-run edge `j -> k`: the condition under which
    /// `step*_{l,A}` recurses into `k` rather than returning.
    ///
    /// [`in_run_successors`] evaluated symbolically, one successor at a time:
    /// a `Branch` splits on its condition, and anything else whose successor
    /// lies inside the run continues unconditionally. A closed condition is
    /// folded by [`in_run_successors`], and folding it here too keeps the two
    /// from disagreeing about where a run can stop.
    ///
    /// `ctx` reads `j`'s own reaching definitions, which is where the branch
    /// condition must be evaluated.
    pub(crate) fn in_run_edge_guard(
        &self,
        p: &ProcInfo,
        j: usize,
        k: usize,
        ctx: &ExprCtx,
    ) -> Result<String, EncodeError> {
        match &p.body[j - 1] {
            Instr::Branch {
                cond,
                then_pc,
                else_pc,
            } => {
                if const_branch_arm(cond).is_some() {
                    return Ok("TRUE".to_string());
                }
                let taken = emit_expr(cond, ctx)?.is_true();
                Ok(match (*then_pc == k, *else_pc == k) {
                    (true, true) => "TRUE".to_string(),
                    (true, false) => taken,
                    _ => format!("(!{taken})"),
                })
            }
            _ => Ok("TRUE".to_string()),
        }
    }

    /// Where the run can stop right after `v`, as a predicate: it reached `v`
    /// and no out-edge is taken. [`AtomicChain`] already refused an exit arm
    /// to a position every step leaves inside the run, so this is only ever
    /// asked where it can be true.
    pub(crate) fn exit_guard(
        chain: &AtomicChain,
        v: usize,
        live: &[String],
        eg: &EdgeGuards,
    ) -> String {
        if chain.succ[v].is_empty() {
            return live[v].clone();
        }
        let out: Vec<String> = chain.succ[v].iter().map(|&t| eg[&(v, t)].clone()).collect();
        format!("({} & !{})", live[v], any_of(&out))
    }

    /// The `DEFINE` graph that composes one process's atomic runs into a
    /// single transition: rule Always', `σ' = step*_{l,A}(σ)`.
    ///
    /// Indexed by position. `p{i}$q{k}$live` is "this transition's run reached
    /// position `k`", true at the firing position `p{i}$pc` names and
    /// propagated along the in-run edges the run's own branch conditions
    /// select. A blocking write at `k` defines `p{i}$q{k}$v$val`, a queued one
    /// `p{i}$q{k}$v$nba_val`, and nothing else defines anything: a read
    /// resolves to the definition reaching it ([`StagedDefs`]), which is the
    /// base rail where the run has not written the name, `p{i}$q{w}$...` where
    /// one path wrote it at `w`, and the φ `p{i}$m{k}$...` where two paths
    /// disagree. The run's result is `p{i}$a$...`, a merge over the positions
    /// it can stop at, and the only name
    /// [`emit_relation`](Self::emit_relation) consumes.
    ///
    /// Everything here is a `DEFINE` over `σ`, so the encoding adds no ghost
    /// state at all.
    pub(crate) fn emit_atomic_chain(&self, i: usize, p: &ProcInfo) -> Result<String, EncodeError> {
        let chain = &p.atomic_chain;
        if chain.is_empty() {
            return Ok(String::new());
        }
        // A capped chain is missing the phis the analysis stopped before
        // placing, so emitting it would resolve a read to a definition the
        // taken path did not make: a wrong verdict, not a failed encode.
        // `Model::build` has already refused it under any finite budget; this
        // is what stops `$BMC_MAX_ATOMIC=0` from turning the refusal off.
        if chain.capped {
            return Err(EncodeError::TooLarge(format!(
                "( atomic ... ) on process {i}: the in-run graph over its {} \
                 position(s) has a dominance frontier this encoder will not \
                 finish walking, so the composed transition cannot be built at \
                 all. Raising $BMC_MAX_ATOMIC raises the point this happens \
                 at; it does not switch it off",
                chain.len()
            )));
        }
        let n = chain.len();
        let w = &p.atomic_writes;

        // The run's reaching definitions, mutated in place by the walk below
        // and read through `ctx` by every expression it lowers.
        let defs = Rc::new(StagedDefs::default());
        let base = self.cur.clone().with_staged(&defs);

        let mut body_out: Vec<String> = vec![String::new(); n];
        let mut eg: EdgeGuards = BTreeMap::new();
        // φ operands, filled in from the predecessor that supplies them.
        let mut phi_ops: BTreeMap<(usize, Rail, String), BTreeMap<usize, String>> = BTreeMap::new();
        // What each exit position leaves behind: the definition of every name
        // the run has written on the way there.
        let mut exit_defs: BTreeMap<usize, Vec<(Rail, String, String)>> = BTreeMap::new();
        let mut assert_at: BTreeMap<usize, String> = BTreeMap::new();
        let mut finish_at: BTreeSet<usize> = BTreeSet::new();
        let mut exit_pc: BTreeMap<usize, String> = BTreeMap::new();

        // SSA renaming over the dominator tree, with an explicit stack: the
        // in-run DAG is as deep as `sv2vs` unrolled the design's loops, so the
        // recursive form is the design's to overflow.
        enum Walk {
            Enter(usize),
            /// Undo every definition pushed since this mark.
            Leave(usize),
        }
        let mut pushed: Vec<(Rail, String)> = Vec::new();
        let mut work: Vec<Walk> = chain.kids[chain.root()]
            .iter()
            .rev()
            .map(|&c| Walk::Enter(c))
            .collect();
        while let Some(step) = work.pop() {
            let v = match step {
                Walk::Leave(mark) => {
                    while pushed.len() > mark {
                        let (rail, m) = pushed.pop().expect("bounded by `mark`");
                        defs.pop(rail, &m);
                    }
                    continue;
                }
                Walk::Enter(v) => v,
            };
            let mark = pushed.len();
            let k = chain.pos[v];

            // A phi is the value on arrival, so it goes in before the
            // position's own reads and is shadowed by its own writes.
            for (rail, names) in [
                (Rail::Val, chain.phi_imm.get(&v)),
                (Rail::Nba, chain.phi_nba.get(&v)),
            ] {
                for m in names.into_iter().flatten() {
                    defs.push(rail, m, format!("p{i}$m{k}${m}"));
                    pushed.push((rail, m.clone()));
                }
            }

            let ctx = base.clone().with_view(RailView::Staged { proc: i, at: k });
            let instr = &p.body[k - 1];
            let mut out = String::new();
            match instr {
                Instr::Blocking { lhs, rhs, .. } => {
                    for (var, val, kwn) in self.assignment_writes(lhs, rhs, false, &ctx)? {
                        let m = mangle(&var);
                        emit!(out, "  p{i}$q{k}${m}$val := {val};");
                        emit!(out, "  p{i}$q{k}${m}$kwn := {kwn};");
                        defs.push(Rail::Val, &m, format!("p{i}$q{k}${m}"));
                        pushed.push((Rail::Val, m));
                    }
                }
                Instr::NonBlocking { lhs, rhs, .. } => {
                    for (var, val, kwn) in self.assignment_writes(lhs, rhs, true, &ctx)? {
                        let m = mangle(&var);
                        emit!(out, "  p{i}$q{k}${m}$nba_val := {val};");
                        emit!(out, "  p{i}$q{k}${m}$nba_kwn := {kwn};");
                        emit!(out, "  p{i}$q{k}${m}$nba_pending := TRUE;");
                        defs.push(Rail::Nba, &m, format!("p{i}$q{k}${m}"));
                        pushed.push((Rail::Nba, m));
                    }
                }
                Instr::Assert { cond, .. } => {
                    assert_at.insert(v, emit_expr(cond, &ctx)?.is_true());
                }
                // EXT(finish)
                // `live` never propagates out of a `( finish )`, so no later
                // position of this run contributes anything; the rest of the
                // halt is global and lives in `emit_relation`.
                Instr::Finish => {
                    finish_at.insert(v);
                }
                _ => {}
            }
            body_out[v] = out;

            // Both of these read this position's outgoing definitions, so
            // they come after its writes.
            for &t in &chain.succ[v] {
                let g = self.in_run_edge_guard(p, k, chain.pos[t], &ctx)?;
                eg.insert((v, t), g);
                for (rail, names) in [
                    (Rail::Val, chain.phi_imm.get(&t)),
                    (Rail::Nba, chain.phi_nba.get(&t)),
                ] {
                    for m in names.into_iter().flatten() {
                        if let Some(prefix) = defs.prefix(rail, m) {
                            phi_ops
                                .entry((t, rail, m.clone()))
                                .or_default()
                                .insert(v, prefix);
                        }
                    }
                }
            }
            if chain.exit[v] {
                let mut got: Vec<(Rail, String, String)> = Vec::new();
                for rail in [Rail::Val, Rail::Nba] {
                    got.extend(defs.live(rail).into_iter().map(|(m, x)| (rail, m, x)));
                }
                exit_defs.insert(v, got);
                // `p$pc` threads through exactly as the micro-step path
                // advances it; a `Wait`/`Delay` moves it to its resume
                // position, which is what parks the process there.
                exit_pc.insert(
                    v,
                    match instr {
                        Instr::Branch {
                            cond,
                            then_pc,
                            else_pc,
                        } => {
                            let c = emit_expr(cond, &ctx)?;
                            ite(&c.is_true(), &then_pc.to_string(), &else_pc.to_string())
                        }
                        // A terminator: end of an `initial` body, or
                        // `( finish )`. `pc` stays put.
                        Instr::Finish => k.to_string(),
                        other if other.successor() == 0 => k.to_string(),
                        other => other.successor().to_string(),
                    },
                );
            }

            work.push(Walk::Leave(mark));
            for &c in chain.kids[v].iter().rev() {
                work.push(Walk::Enter(c));
            }
        }

        // `live`, in topological order so a predecessor is always named
        // before it is read. One way in, taken unconditionally, is the same
        // predicate as its predecessor's, so it is not named again.
        let mut live: Vec<String> = vec![String::new(); n];
        let mut live_out = String::new();
        for &v in &chain.rpo {
            let k = chain.pos[v];
            let mut arms: Vec<String> = Vec::new();
            if chain.entry[v] {
                arms.push(format!("(p{i}$pc = {k})"));
            }
            for &j in &chain.pred[v] {
                let g = &eg[&(j, v)];
                arms.push(if g == "TRUE" {
                    live[j].clone()
                } else {
                    format!("({} & {g})", live[j])
                });
            }
            let inherited =
                !chain.entry[v] && chain.pred[v].len() == 1 && eg[&(chain.pred[v][0], v)] == "TRUE";
            if inherited {
                live[v] = live[chain.pred[v][0]].clone();
            } else {
                emit!(live_out, "  p{i}$q{k}$live := {};", any_of(&arms));
                live[v] = format!("p{i}$q{k}$live");
            }
        }

        // The phis. An arm per in-run predecessor, guarded by the edge that
        // reaches this position from it; the `TRUE :` fall-back is the base
        // rail, which is both "the run entered here" and "no path that got
        // here ever wrote the name".
        let mut phi_out = String::new();
        for (rail, sites) in [(Rail::Val, &chain.phi_imm), (Rail::Nba, &chain.phi_nba)] {
            for (&v, names) in sites {
                let k = chain.pos[v];
                for m in names {
                    let ops = phi_ops.get(&(v, rail, m.clone()));
                    for suffix in rail.suffixes() {
                        let arms: Vec<(String, String)> = chain.pred[v]
                            .iter()
                            .map(|&j| {
                                let g = &eg[&(j, v)];
                                let guard = if g == "TRUE" {
                                    live[j].clone()
                                } else {
                                    format!("({} & {g})", live[j])
                                };
                                let src = ops
                                    .and_then(|o| o.get(&j))
                                    .cloned()
                                    .unwrap_or_else(|| m.clone());
                                (guard, format!("{src}${suffix}"))
                            })
                            .collect();
                        emit!(
                            phi_out,
                            "  p{i}$m{k}${m}${suffix} := {};",
                            case_of(&arms, &format!("{m}${suffix}"), SLOT_INDENT)
                        );
                    }
                }
            }
        }

        // The result: a merge over the positions the run can stop at. Exactly
        // one of them fires per firing run, so the arms are exclusive and
        // their order carries no meaning.
        let mut merge: BTreeMap<(Rail, String), Vec<(String, String)>> = BTreeMap::new();
        let mut pc_arms: Vec<(String, String)> = Vec::new();
        let mut flag_arms: Vec<(String, String)> = Vec::new();
        let mut dl_arms: Vec<(String, String)> = Vec::new();
        let mut fail_arms: Vec<String> = Vec::new();
        let mut seen_arms: Vec<String> = Vec::new();
        let mut fin_arms: Vec<String> = Vec::new();
        for v in 0..n {
            if let Some(cond) = assert_at.get(&v) {
                fail_arms.push(format!("({} & !{cond})", live[v]));
                seen_arms.push(live[v].clone());
            }
            // EXT(finish)
            if finish_at.contains(&v) {
                fin_arms.push(live[v].clone());
            }
            if !chain.exit[v] {
                continue;
            }
            let k = chain.pos[v];
            let instr = &p.body[k - 1];
            let g = Self::exit_guard(chain, v, &live, &eg);
            pc_arms.push((g.clone(), exit_pc[&v].clone()));
            flag_arms.push((g.clone(), Self::step_flag_at(instr).to_string()));
            if let Instr::Delay { ticks, time, .. } = instr {
                // `t` does not advance inside a run, only `sched = time`
                // moves it, so the deadline is relative to the `t` the whole
                // transition started from. EXT(relative-time) has no `t` to be
                // relative to and writes the countdown itself, which is the
                // same value for the same reason.
                dl_arms.push((g.clone(), self.delay_deadline(*ticks, time)?));
            }
            for (rail, m, prefix) in exit_defs.remove(&v).into_iter().flatten() {
                merge
                    .entry((rail, m))
                    .or_default()
                    .push((g.clone(), prefix));
            }
        }
        // The written set decided which result rails exist, so a definition
        // for a name outside it has nowhere to land, and dropping it silently
        // would lose a write. `atomic_writes_of` reads the same targets
        // `assignment_writes` does, so this cannot fire; it is here because
        // the two are separate walks and only one is consulted before the
        // model is built.
        for (rail, m) in merge.keys() {
            if !w.writes(*rail, m) {
                return Err(EncodeError::Unsupported(format!(
                    "internal: process {i} writes `{m}` inside its composed run, \
                     which is not in its atomic written set"
                )));
            }
        }

        let mut exit_out = String::new();
        emit!(
            exit_out,
            "  p{i}$a$pc := {};",
            case_of(&pc_arms, &format!("p{i}$pc"), SLOT_INDENT)
        );
        emit!(
            exit_out,
            "  p{i}$a$flag := {};",
            case_of(&flag_arms, &format!("p{i}$flag"), SLOT_INDENT)
        );
        emit!(
            exit_out,
            "  p{i}$a$deadline := {};",
            case_of(&dl_arms, &format!("p{i}$deadline"), SLOT_INDENT)
        );
        emit!(exit_out, "  p{i}$a$fail := {};", any_of(&fail_arms));
        emit!(exit_out, "  p{i}$a$seen := {};", any_of(&seen_arms));
        emit!(exit_out, "  p{i}$a$fin := {};", any_of(&fin_arms));
        // Declaration order, not the written set's own, so the result rails
        // stay in the order everything else in the module is written in.
        let mut staged_names = 0usize;
        for (name, _) in &self.vars {
            let m = mangle(name);
            for (rail, suffixes) in [
                (Rail::Val, Rail::Val.suffixes()),
                (Rail::Nba, Rail::Nba.suffixes()),
            ] {
                if !w.writes(rail, &m) {
                    continue;
                }
                staged_names += 1;
                let from = merge.get(&(rail, m.clone()));
                for suffix in suffixes {
                    let arms: Vec<(String, String)> = from
                        .into_iter()
                        .flatten()
                        .map(|(g, prefix)| (g.clone(), format!("{prefix}${suffix}")))
                        .collect();
                    emit!(
                        exit_out,
                        "  p{i}$a${m}${suffix} := {};",
                        case_of(&arms, &format!("{m}${suffix}"), SLOT_INDENT)
                    );
                }
            }
        }

        // `live_0` is "this transition fires the run", so it ranges over the
        // firing positions, not every position of the set, which would also
        // claim the ones a run only ever passes through.
        let live0 = any_of(
            &p.atomic_entries()
                .iter()
                .map(|k| format!("(p{i}$pc = {k})"))
                .collect::<Vec<_>>(),
        );
        let mut out = String::new();
        emit!(
            out,
            "  -- process {i}: composed atomic run, {n} position(s), \
             {} in-run edge(s), {} exit(s), {staged_names} staged name(s) \
             (rule Always')",
            chain.edges,
            chain.exits
        );
        emit!(out, "  p{i}$a0$live := {live0};");
        out.push_str(&live_out);
        for text in &body_out {
            out.push_str(text);
        }
        out.push_str(&phi_out);
        out.push_str(&exit_out);
        Ok(out)
    }

    /// Whether this design carries an `( atomic ... )` set at all.
    pub(crate) fn has_atomic(&self) -> bool {
        self.procs.iter().any(|p| !p.atomic.is_empty())
    }
}

/// Rule Always' as arms: the composed run's merged result in front of the
/// per-position arms, and its own `a` / `seen` / `( finish )` sites.
pub(crate) fn atomic(m: &Model, r: &mut Relation) -> Result<(), EncodeError> {
    // The chains first: everything below consumes their final stage. A `DEFINE`
    // is an equation, so being named from an earlier line is fine anyway.
    for (i, p) in m.procs.iter().enumerate() {
        r.defines.push_str(&m.emit_atomic_chain(i, p)?);
    }
    for (i, p) in m.procs.iter().enumerate() {
        // Gated on the chain, not on set membership: a set no run can reach has
        // positions but no chain, and so no `p{i}$a$...` to consume. Its
        // positions are unreachable either way, which is why they can lose their
        // micro-step arms without losing behaviour.
        if p.atomic_chain.is_empty() {
            continue;
        }
        // `live_0`: "this transition's firing position is in a set".
        let fired = format!("sched = p{i} & p{i}$a0$live");
        r.arm(
            Slot::StepFlag(i),
            Prio::Composed,
            &fired,
            &format!("p{i}$a$flag"),
        );
        r.arm(Slot::Pc(i), Prio::Composed, &fired, &format!("p{i}$a$pc"));
        r.arm(
            Slot::Deadline(i),
            Prio::Composed,
            &fired,
            &format!("p{i}$a$deadline"),
        );
        r.gate(Slot::Assert, &format!("({fired} & p{i}$a$fail)"));
        r.gate(Slot::Seen, &format!("({fired} & p{i}$a$seen)"));
        // EXT(finish)
        r.gate(Slot::Finish, &format!("({fired} & p{i}$a$fin)"));

        // One arm for the whole run, delivering its merged result. Only the
        // variables the run can actually write get one; the chain does not name
        // the rest at all, so a name outside the written set has nothing to read.
        let guard = format!("({fired})");
        let w = &p.atomic_writes;
        for (name, _) in &m.vars {
            let mu = mangle(name);
            if w.writes(Rail::Val, &mu) {
                r.write_x(
                    name,
                    Prio::Rule,
                    &guard,
                    &format!("p{i}$a${mu}$val"),
                    &format!("p{i}$a${mu}$kwn"),
                );
            }
            if w.writes(Rail::Nba, &mu) {
                r.write_y(
                    name,
                    Prio::Rule,
                    &guard,
                    &format!("p{i}$a${mu}$nba_val"),
                    &format!("p{i}$a${mu}$nba_kwn"),
                    &format!("p{i}$a${mu}$nba_pending"),
                );
            }
        }
    }
    Ok(())
}
