//! The paper's semantics, and nothing else: one function per printed rule,
//! plus `upd_v`'s wake side-effect and the priority order `<_σ`.
//!
//! Each function contributes guarded arms to [`Relation`] slots and never
//! writes an SMV section, so the reading order here is the reading order of the
//! rule figure. Nothing in this file decides where an arm lands — that is
//! [`Relation::render`].
//!
//! | this file | paper |
//! |---|---|
//! | [`rule_cont_assign`](Model::rule_cont_assign) | rule ContAssign |
//! | [`rule_always`](Model::rule_always) | rule Always, via `step_{l,i}` over the flattened body |
//! | [`rule_nba`](Model::rule_nba) | rule NBA |
//! | [`rule_time`](Model::rule_time) | rule Time |
//! | [`upd`](Model::upd) | `upd_v`: the `$chg` comparison and the wakes it triggers |
//! | [`order`](Model::order) | `<_σ`, the priority premise `∀ l' ≠ l . l' ≮_σ l` |
//!
//! What is *not* here is in `ext/`, one file per name in the `EXT(...)` table
//! ([`crate::encode`]); the `EXT(...)` markers that remain below sit on the
//! handful of places where an extension is woven into a rule rather than added
//! on top of it, and each says which file owns it.

use super::*;

impl Model<'_> {
    /// Rule ContAssign: `l : assign v = e` fires, writes `x(v)`, and leaves the
    /// process `wait_update` until `upd_v` re-enables it.
    ///
    /// A continuous assignment has no program counter and no deadline, so both
    /// keep the values `σ₀` gave them — `p$pc` is pinned at 1 rather than
    /// falling back to itself.
    pub(crate) fn rule_cont_assign(&self, r: &mut Relation) -> Result<(), EncodeError> {
        for (i, p) in self.procs.iter().enumerate() {
            let Some((lhs, rhs)) = p.cont else { continue };
            // EXT(bundled) — `sched_of`, which is `ext/bundled.rs`'s one
            // non-additive seam: a member of a `( bundled ... )` set fires
            // under the set's `sched` value, so every member's write lands
            // under one shared guard and rule ContAssign' *is* this rule with
            // that substitution.
            let fire = self.sched_of(i);
            let guard = format!("(sched = {fire})");
            for (n, v, k) in self.assignment_writes(lhs, rhs, false, &self.cur)? {
                r.write_x(&n, Prio::Rule, &guard, &v, &k);
            }
            // Under ContAssign' the whole set goes `wait_update` together,
            // including members that were already waiting, whose write the rule
            // still applies and whose reads have not changed, so it is a no-op.
            r.arm(
                Slot::StepFlag(i),
                Prio::Rule,
                &format!("sched = {fire}"),
                "wait_update",
            );
            r.pin_default(Slot::Pc(i), "1");
            // EXT(bundled): a member has no `sched` value of its own, so the
            // premise is the set's and lives in `ext/bundled.rs`.
            if p.bundle.is_none() {
                r.gate(
                    Slot::Eligible,
                    &format!("(sched = p{i} -> p{i}$flag = ready)"),
                );
            }
        }
        Ok(())
    }

    /// Rule Always: `l : always @(ee) S` fires at the position `p$pc` names and
    /// applies `step_{l,i}` — one position of the flattened body per micro-step.
    ///
    /// The whole body is one `case` over `p$pc`, so the arms are per position
    /// and pairwise disjoint. What each position contributes:
    ///
    /// | position | `x` / `y` | `p$flag` | `p$pc` | `p$deadline` |
    /// |---|---|---|---|---|
    /// | `:=` | writes `x` | `ready` | successor | — |
    /// | `<=` | writes `y` | `ready` | successor | — |
    /// | `if` | — | `ready` | either arm | — |
    /// | `@(ee)` | — | `wait_event` | resume | — |
    /// | `#d` | — | `delayed` | resume | `t + d` |
    /// | `assert` | — | `ready` | successor | — |
    ///
    /// A body that runs off its end (an `initial`) goes `finished` with `p$pc`
    /// where it stood; an `always` wraps to position 1.
    pub(crate) fn rule_always(&self, r: &mut Relation) -> Result<(), EncodeError> {
        for (i, p) in self.procs.iter().enumerate() {
            if p.cont.is_some() {
                continue;
            }
            let mut flag_arms: Vec<(String, String)> = Vec::new();
            let mut pc_arms: Vec<(String, String)> = Vec::new();
            let mut dl_arms: Vec<(String, String)> = Vec::new();
            // The fallback each per-position `case` ends with, named once so
            // `step_arm` can drop an arm that only restates it.
            let frame_pc = format!("p{i}$pc");
            let frame_dl = format!("p{i}$deadline");
            // EXT(atomic) — `atomic` and the `continue` it guards; see
            // `ext/atomic.rs`. Empty for a process carrying no set, which is
            // what leaves the per-position arms below as the core rule.
            let atomic = p.atomic_positions();
            for (k0, instr) in p.body.iter().enumerate() {
                let pc = k0 + 1;
                let at = format!("p{i}$pc = {pc}");
                // EXT(atomic)
                // A position inside an atomic run has no micro-step of its own:
                // the composed transition delivers the whole run's effect at
                // once. Its wake predicate survives, in [`upd`](Self::upd): a
                // run that ends by parking needs one as a lone `Wait` would.
                if atomic.contains(&pc) {
                    continue;
                }
                Self::step_arm(
                    &mut flag_arms,
                    &at,
                    Self::step_flag_at(instr).to_string(),
                    FINISHED,
                );
                let guard = format!("(sched = p{i} & {at})");
                match instr {
                    Instr::Blocking { lhs, rhs, .. } => {
                        for (n, v, k) in self.assignment_writes(lhs, rhs, false, &self.cur)? {
                            r.write_x(&n, Prio::Rule, &guard, &v, &k);
                        }
                        Self::step_arm(&mut pc_arms, &at, Self::pc_after(instr, i), &frame_pc);
                    }
                    Instr::NonBlocking { lhs, rhs, .. } => {
                        for (n, v, k) in self.assignment_writes(lhs, rhs, true, &self.cur)? {
                            r.write_y(&n, Prio::Rule, &guard, &v, &k, "TRUE");
                        }
                        Self::step_arm(&mut pc_arms, &at, Self::pc_after(instr, i), &frame_pc);
                    }
                    Instr::Branch {
                        cond,
                        then_pc,
                        else_pc,
                    } => {
                        let c = emit_expr(cond, &self.cur)?;
                        let to = ite(&c.is_true(), &then_pc.to_string(), &else_pc.to_string());
                        Self::step_arm(&mut pc_arms, &at, to, &frame_pc);
                    }
                    Instr::Wait { next, .. } => {
                        Self::step_arm(&mut pc_arms, &at, next.to_string(), &frame_pc)
                    }
                    Instr::Delay { ticks, time, next } => {
                        let dl = self.delay_deadline(*ticks, time)?;
                        Self::step_arm(&mut dl_arms, &at, dl, &frame_dl);
                        Self::step_arm(&mut pc_arms, &at, next.to_string(), &frame_pc);
                    }
                    // EXT(finish): see `ext/finish.rs`, which turns these sites
                    // into the global `finishing` gate.
                    Instr::Finish => {
                        r.gate(Slot::Finish, &format!("(sched = p{i} & {at})"));
                        // A terminator, so it contributes no arm to either:
                        // `pc` stays where the end of an `initial` body would
                        // leave it, which is this `case`'s own fallback, and
                        // `step_flag_at` already answered `finished`.
                    }
                    Instr::Assert { cond, .. } => {
                        let c = emit_expr(cond, &self.cur)?;
                        // A failed assertion raises `a` immediately; reaching it
                        // at all raises `seen`, whatever the condition was.
                        r.gate(
                            Slot::Assert,
                            &format!("(sched = p{i} & {at} & !{})", c.is_true()),
                        );
                        r.gate(Slot::Seen, &format!("(sched = p{i} & {at})"));
                        Self::step_arm(&mut pc_arms, &at, Self::pc_after(instr, i), &frame_pc);
                    }
                    Instr::Noop { .. } => {
                        Self::step_arm(&mut pc_arms, &at, Self::pc_after(instr, i), &frame_pc)
                    }
                }
            }
            // Each is one arm of a slot `case`, so the per-position `case`
            // nested inside it hangs off the arm's own line.
            //
            // `p$pc` and `p$deadline` get an arm only where some position moves
            // them. With none — every position absorbed into a composed run, or
            // a body with no `#d` in it at all — the arm would restate the
            // slot's own fallback under a guard. Dropping it is exact rather
            // than opportunistic: the only later arms on either slot are
            // `EXT(atomic)`'s, which sorts *above* at `Prio::Composed`, and
            // `EXT(relative-time)`'s, guarded on the disjoint `sched = time`.
            // So the guard that used to hit the dead arm now reaches the
            // fallback, which is the value the arm carried.
            //
            // `p$flag` keeps its arm unconditionally: with `flag_arms` empty
            // the value is `finished`, which is *not* this slot's fallback, so
            // that one is a claim the rule really makes.
            r.arm(
                Slot::StepFlag(i),
                Prio::Rule,
                &format!("sched = p{i}"),
                &case_of(&flag_arms, FINISHED, ARM_INDENT),
            );
            if !pc_arms.is_empty() {
                r.arm(
                    Slot::Pc(i),
                    Prio::Rule,
                    &format!("sched = p{i}"),
                    &case_of(&pc_arms, &frame_pc, ARM_INDENT),
                );
            }
            if !dl_arms.is_empty() {
                r.arm(
                    Slot::Deadline(i),
                    Prio::Rule,
                    &format!("sched = p{i}"),
                    &case_of(&dl_arms, &frame_dl, ARM_INDENT),
                );
            }
            r.gate(
                Slot::Eligible,
                &format!("(sched = p{i} -> p{i}$flag = ready)"),
            );
        }
        Ok(())
    }

    /// One per-position arm, unless the rule's answer at that position *is*
    /// the `case`'s own fallback — the end of an `initial` body leaving `p$pc`
    /// where it stood, or `step_flag_at` saying `finished` under a `finished`
    /// default. The arms are keyed on pairwise-disjoint `p$pc = k`, so an
    /// omitted one falls through to exactly the value it would have carried;
    /// what goes is the restatement, not a case.
    fn step_arm(arms: &mut Vec<(String, String)>, at: &str, value: String, frame: &str) {
        if value != frame {
            arms.push((at.to_string(), value));
        }
    }

    /// Where `p$pc` goes after a position with one successor. `0` is the
    /// `finished` sentinel the end of an `initial` body carries, and there
    /// `p$pc` stays put.
    fn pc_after(instr: &Instr, i: usize) -> String {
        match instr.successor() {
            0 => format!("p{i}$pc"),
            next => next.to_string(),
        }
    }

    /// Rule NBA: with nothing ready and `y ≠ ∅`, commit the whole of `y` into
    /// `x` and empty it. One `sched` value for the rule, so its arms are
    /// disjoint from every step's.
    pub(crate) fn rule_nba(&self, r: &mut Relation) {
        for (name, _) in &self.vars {
            if self.free.contains(name) {
                continue;
            }
            let m = mangle(name);
            // `x' ← y` for every `v ∈ dom(y)`. Not a `write_x`: the commit is
            // rule NBA's, not a step's, and `quiet_step` must not see it.
            let commit = format!("(sched = nba & {m}$nba_pending)");
            r.arm(
                Slot::Val(name.clone()),
                Prio::Rule,
                &commit,
                &format!("{m}$nba_val"),
            );
            r.arm(
                Slot::Kwn(name.clone()),
                Prio::Rule,
                &commit,
                &format!("{m}$nba_kwn"),
            );
            r.arm(
                Slot::NbaPending(name.clone()),
                Prio::Rule,
                "(sched = nba)",
                "FALSE",
            );
        }
        // EXT(zero-delay): the `!zero_delay_due` conjunct is the premise
        // §Discussion adds to this rule; `ext/zero_delay.rs` defines it.
        r.gate(
            Slot::Eligible,
            "(sched = nba -> (!any_ready & nba_pending_any & !zero_delay_due))",
        );
        // The two quiescence premises, `¬∃ ready` and `y ≠ ∅`. Rule Time and
        // the 0-delay rule read the same names rather than restating them.
        let any_ready = any_of(
            &(0..self.procs.len())
                .map(|i| format!("(p{i}$flag = ready)"))
                .collect::<Vec<_>>(),
        );
        let pending = any_of(
            &self
                .vars
                .iter()
                .filter(|(n, _)| !self.free.contains(n))
                .map(|(n, _)| format!("({}$nba_pending)", mangle(n)))
                .collect::<Vec<_>>(),
        );
        emit!(
            r.defines,
            "  -- rule NBA premises: no ready process, y != 0"
        );
        emit!(r.defines, "  any_ready := {any_ready};");
        emit!(r.defines, "  nba_pending_any := {pending};");
    }

    /// Rule Time: with nothing ready and `y = ∅`, advance `t` and wake every
    /// process whose deadline is the new `t`.
    ///
    /// `t' = t + 1`, stuttering at the design's time bound rather than
    /// deadlocking: `N` lives in `t$new`'s guard, not in `t`'s type, so every
    /// state keeps a successor.
    pub(crate) fn rule_time(&self, r: &mut Relation) {
        // EXT(relative-time): both halves below are about `t`, which that
        // encoding does not have. `ext/relative_time.rs` contributes the
        // countdown forms of each; the eligibility premise is shared and stays
        // here, since it is the rule's own and mentions no clock.
        if self.time == TimeRule::Relative {
            r.gate(
                Slot::Eligible,
                "(sched = time -> (!any_ready & !nba_pending_any & !zero_delay_due))",
            );
            return;
        }
        // EXT(jump-to-deadline): the alternative `t'`, in `ext/jump_to_deadline.rs`.
        // The rule the paper *prints* is this one.
        if self.time == TimeRule::Increment {
            r.arm(
                Slot::Time,
                Prio::Rule,
                &format!("sched = time & t < {}", self.time_const(self.time_bound)),
                &format!("t + {}", self.time_const(1)),
            );
        }
        for (i, p) in self.procs.iter().enumerate() {
            // A continuous assignment is never `delayed`, so it has no deadline
            // for this rule to reach.
            if p.cont.is_some() {
                continue;
            }
            r.arm(
                Slot::StepFlag(i),
                Prio::Rule,
                &format!("sched = time & p{i}$flag = delayed & p{i}$deadline = t$new"),
                "ready",
            );
        }
        // EXT(zero-delay): the `!zero_delay_due` conjunct, as in rule NBA.
        r.gate(
            Slot::Eligible,
            "(sched = time -> (!any_ready & !nba_pending_any & !zero_delay_due))",
        );
    }

    /// `upd_v`: `σ(v) ≠ σ'(v)` per variable, and the wakes it triggers.
    ///
    /// The comparison is the `{m}$chg` `DEFINE`; a waiting process's own wake
    /// predicate is `p{i}$wake`, and `next(p{i}$flag)`'s one arm turns it into
    /// `ready`. A continuous assignment wakes on any name its right-hand side
    /// reads (including its own target — that is just the self-wake); a
    /// procedural process wakes on `trigger(ee, σ, σ')` at the position it is
    /// parked at.
    ///
    /// Departure from the paper: the wake skips an `Always` process that fired
    /// in this same micro-step — its status is whatever `step_{l,i}` produced.
    pub(crate) fn upd(&self, r: &mut Relation) -> Result<(), EncodeError> {
        emit!(
            r.defines,
            "  -- upd_v: sigma(v) != sigma'(v) per name, and the wake it triggers"
        );
        for (name, _) in &self.vars {
            let m = mangle(name);
            // Canonical under the merge, raw under the split; see
            // [`rails_differ`](Self::rails_differ).
            emit!(
                r.defines,
                "  {m}$chg := {};",
                self.rails_differ(&m, "", "new_")
            );
        }
        for (i, p) in self.procs.iter().enumerate() {
            match p.cont {
                Some(_) => {
                    let woken = any_of(
                        &p.reads
                            .iter()
                            .filter(|n| self.cur.width_of(n).is_some())
                            .map(|n| format!("{}$chg", mangle(n)))
                            .collect::<Vec<_>>(),
                    );
                    emit!(r.defines, "  p{i}$wake := {woken};");
                }
                None => {
                    // Keyed on the resume position, not the `Wait`'s own:
                    // firing a `Wait` at `k` parks the process and already
                    // advances `p$pc` to `next`, so while parked `p$pc = next`
                    // and a `case` keyed on `k` can never hold. OR'd per resume
                    // position, in case two `Wait`s ever shared one. Every
                    // `Wait` contributes, in a set or not: EXT(atomic) removes
                    // a position's micro-step, never its wake.
                    let mut by_resume: BTreeMap<usize, Vec<String>> = BTreeMap::new();
                    for instr in &p.body {
                        if let Instr::Wait { items, next } = instr {
                            by_resume
                                .entry(*next)
                                .or_default()
                                .push(self.trigger_any(items)?);
                        }
                    }
                    let at = |key: &str| -> Vec<(String, String)> {
                        by_resume
                            .iter()
                            .map(|(resume, trigs)| {
                                (format!("p{i}${key} = {resume}"), any_of(trigs))
                            })
                            .collect()
                    };
                    // EXT(fuse): the `if` arm; see `ext/fuse_nba.rs`. Under the
                    // fold the wake does apply to the process that just fired —
                    // the step and the commit are two actions in one transition,
                    // and omitting it would park a process that clocks itself
                    // off its own `<=` for ever. It is then the position the
                    // *step* leaves that the predicate is keyed on.
                    if self.fuse == Fusion::Quiescent {
                        emit!(
                            r.defines,
                            "  p{i}$wake := {};",
                            case_of(
                                &[(
                                    format!("sched = p{i}"),
                                    format!(
                                        "(fuse_nba & {})",
                                        case_of(&at("base_pc"), "FALSE", ARM_INDENT)
                                    ),
                                )],
                                &case_of(&at("pc"), "FALSE", ARM_INDENT),
                                SLOT_INDENT,
                            )
                        );
                    } else {
                        emit!(
                            r.defines,
                            "  p{i}$wake := (sched != p{i} & {});",
                            case_of(&at("pc"), "FALSE", SLOT_INDENT)
                        );
                    }
                }
            }
            // The status the rule left, re-enabled. A continuous assignment
            // parks in `wait_update`, a procedural process in `wait_event`.
            let parked = match p.cont {
                Some(_) => "wait_update",
                None => "wait_event",
            };
            r.arm(
                Slot::Flag(i),
                Prio::Rule,
                &format!("p{i}$base_flag = {parked} & p{i}$wake"),
                "ready",
            );
        }
        Ok(())
    }

    /// The priority order `<_σ`, as the premise `∀ l' ≠ l . l' ≮_σ l`: each
    /// action is forbidden while an earlier one is eligible. Empty at
    /// [`SchedOrder::Free`], where `<_σ = ∅` and every eligible action may go.
    ///
    /// Emitted as a prefix chain so the text is O(|P|) and not O(|P|²):
    ///
    /// ```smv
    /// DEFINE ready_below_0 := FALSE;
    /// DEFINE ready_below_1 := (ready_below_0 | (p0$flag = ready));
    /// INVAR (sched = p1 -> !ready_below_1) & ...
    /// ```
    ///
    /// Three traps in that chain:
    ///
    /// * Order eligibility, not existence — `ready_below_*` reuses the
    ///   eligibility `INVAR`'s own "is ready", so a parked or finished earlier
    ///   process blocks nothing. Ordering existence would deadlock the model.
    /// * The relation stays total: the first eligible action has nothing
    ///   eligible below it, and "some process action is eligible" is exactly
    ///   `any_ready`, so `nba`/`zero_delay`/`time` are unaffected.
    /// * A bundle is one action, at its members' minimum index; its internal
    ///   order is not a schedule choice. `nba`, `zero_delay` and `time` are not
    ///   in the order at all — they already require `!any_ready`.
    pub(crate) fn order(&self, r: &mut Relation) {
        if self.order == SchedOrder::Free {
            return;
        }
        // One entry per scheduler action, in source order: its `sched` value
        // and the premise that makes it eligible.
        let mut actions: Vec<(String, String)> = Vec::new();
        // EXT(comb-start): `deferred` and `group`; see `ext/comb_start.rs`. At
        // `CombStart::Free` nothing is deferred and the order is source order
        // outright.
        // The `always_comb` group, held back and appended: an `always_comb`
        // action sorts after every other action rather than at its source
        // position. Source order alone would let a low-labelled `always_comb`
        // block a higher-labelled `initial` that the start-order `INVAR`
        // forbids it to precede, leaving a state with no eligible action at
        // all. `<_σ` still orders within each group.
        let mut deferred: Vec<(String, String)> = Vec::new();
        let mut seen: BTreeSet<usize> = BTreeSet::new();
        let group = self.comb_ordered();
        for (i, p) in self.procs.iter().enumerate() {
            match p.bundle {
                None => {
                    let action = (format!("p{i}"), format!("(p{i}$flag = ready)"));
                    match group && p.kind == ProcKind::Comb {
                        true => deferred.push(action),
                        false => actions.push(action),
                    }
                }
                // EXT(bundled)
                // A bundle is a set of continuous assigns, never an
                // `always_comb`, so it is always in the leading group.
                Some(b) if seen.insert(b) => {
                    let ready = any_of(
                        &self.bundles[b]
                            .iter()
                            .map(|j| format!("(p{j}$flag = ready)"))
                            .collect::<Vec<_>>(),
                    );
                    actions.push((format!("b{b}"), ready));
                }
                Some(_) => {}
            }
        }
        actions.append(&mut deferred);
        emit!(
            r.defines,
            "  -- <_sigma: the prefix chain \"some earlier action is eligible\""
        );
        for (k, (sched, _)) in actions.iter().enumerate() {
            match k {
                0 => emit!(r.defines, "  ready_below_0 := FALSE;"),
                _ => emit!(
                    r.defines,
                    "  ready_below_{k} := (ready_below_{} | {});",
                    k - 1,
                    actions[k - 1].1
                ),
            }
            // `ready_below_0` is `FALSE`, so the first action's clause would be
            // a tautology; the DEFINE is still emitted to anchor the chain.
            if k > 0 {
                r.gate(
                    Slot::Eligible,
                    &format!("(sched = {sched} -> !ready_below_{k})"),
                );
            }
        }
    }
}
