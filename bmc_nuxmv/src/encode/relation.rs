//! The transition relation as a data structure, and the renderer that flushes
//! it into SMV.
//!
//! SMV forces a shape the paper does not have: every `next(v)` must be one
//! `ASSIGN` and every equation one `DEFINE`, so an encoder that writes strings
//! as it goes is organised by output section and each SOS rule ends up smeared
//! across all of them. [`Relation`] inverts that. A rule *contributes guarded
//! arms to named slots* — one [`Slot`] per component of `σ = (x, y, s, t, a)`,
//! plus the eligibility `INVAR` — and [`Relation::render`] is the only place
//! that knows what section an arm lands in.
//!
//! Two invariants the type holds that line order used to:
//!
//! * **Precedence is declared.** An SMV `case` is first-match-wins, so where
//!   two arms can hold at once their physical order *is* the semantics. [`Prio`]
//!   states that ladder once — a halt beats a composed run beats a plain rule —
//!   instead of leaving it to the order the emitters happen to run in. Arms of
//!   equal [`Prio`] are emitted in contribution order and must be pairwise
//!   disjoint; nothing checks that, but it is what makes their order free.
//! * **A slot's fallback is the state it names.** `case_of`'s default is
//!   `σ(v)`, `σ(p)`'s field, `t` — the component keeps its value when no rule
//!   writes it. A rule that has a different fallback says so once, via
//!   [`Relation::pin_default`], rather than by emitting a `case` of its own.

use super::*;

/// Indent of every statement [`Relation::render`] writes, and so of every slot
/// `case` that is one statement's right-hand side.
pub(crate) const SLOT_INDENT: usize = 2;

/// Indent of an arm inside a slot `case` — what a `case` nested as an arm value
/// hangs off. `rules.rs` builds those before `render` places them, so the depth
/// is stated here rather than discovered.
pub(crate) const ARM_INDENT: usize = SLOT_INDENT + 2;

/// Where an arm lands: one variant per component of `σ = (x, y, s, t, a)`,
/// plus the two guard-only accumulators and the eligibility `INVAR`.
///
/// `s(p)` is two slots deep because `upd_v`'s wake reads the status the rule
/// left: [`StepFlag`](Slot::StepFlag) is `step_{l,i}`'s own answer, published
/// as the `p{i}$base_flag` `DEFINE`, and [`Flag`](Slot::Flag) is that with the
/// wake on top, published as `next(p{i}$flag)`. Nothing else needs the two
/// layers, so nothing else has them.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Slot {
    // `x(v)`, by source name.
    Val(String),
    Kwn(String),
    // `y(v)`, by source name. `Pending` is `v ∈ dom(y)`.
    NbaVal(String),
    NbaKwn(String),
    NbaPending(String),
    // `s(p)`, by process index.
    StepFlag(usize),
    Flag(usize),
    Pc(usize),
    Deadline(usize),
    /// `t`, published as the `t$new` `DEFINE`.
    Time,
    /// `a`: guard-only, `next(a) := a | (any arm's guard)`.
    Assert,
    /// The non-vacuity witness `seen`, the same sites as [`Assert`](Slot::Assert)
    /// without the condition. Guard-only.
    Seen,
    // EXT(finish)
    /// `( finish )` sites: guard-only, and read by `ext::finish` rather than
    /// by [`Relation::render`], since the halt it feeds is one `DEFINE` the
    /// core has no component for.
    Finish,
    /// The premises of the scheduler's choice, one `INVAR` conjunct per arm.
    /// Guard-only.
    Eligible,
}

/// The precedence ladder of a `case`. Lower comes first, so lower wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Prio {
    // EXT(finish)
    /// The global halt: a halted process is never rescheduled and a queued
    /// `<=` is never applied, so this outranks every rule.
    Halt,
    // EXT(atomic)
    /// A composed atomic run, which delivers a whole run's effect where the
    /// rule below it would deliver one position's. Both match when the firing
    /// position is in a set, which is exactly why this is above `Rule`.
    Composed,
    /// A rule of the paper's semantics. Arms at this level are disjoint (they
    /// are keyed on distinct `sched` values, or on distinct positions of one
    /// process), so their relative order carries nothing.
    Rule,
}

/// One `case` arm, or one guard on a guard-only slot (`value` unused).
#[derive(Debug, Clone)]
struct Arm {
    prio: Prio,
    guard: String,
    value: String,
    /// The rule or extension this arm came from, printed as a trailing comment
    /// on its line. Taken from the [`in_rule`](Relation::in_rule) scope the
    /// emitter runs inside, never passed per call site.
    origin: &'static str,
}

/// The whole micro-step relation before it is text: guarded arms per slot,
/// plus the named equations and assignments no component of `σ` owns.
#[derive(Default)]
pub(crate) struct Relation {
    arms: BTreeMap<Slot, Vec<Arm>>,
    /// Slots whose `case` fallback is not the state they name; see
    /// [`pin_default`](Self::pin_default).
    defaults: BTreeMap<Slot, String>,
    /// `DEFINE` equations that are not a slot: `{m}$chg`, the scheduler
    /// predicates, the composed atomic chains, each extension's own gate.
    pub(crate) defines: String,
    /// `ASSIGN`s that are not a component of `σ` — today only
    /// `next(p{i}$started)`.
    pub(crate) assigns: String,
    /// Declared names some step writes immediately, recorded by
    /// [`write_x`](Self::write_x).
    ///
    /// Kept rather than read back off the arms because rule NBA's commit lands
    /// in the same slot as a step's write, so "a step can move `v`" is not a
    /// question about [`Slot::Val`]'s contents. `ext::fuse_nba` is the only
    /// reader; its side condition is exactly this set.
    pub(crate) step_written: BTreeSet<String>,
    // EXT(fuse)
    /// Whether the post-state is emitted in two layers: `$step_*` carries the
    /// slots' arms and `$new_*` the absorbed commit on top. Set by
    /// `ext::fuse_nba`, and read here because the redirect is what the two
    /// layers *are*.
    pub(crate) fused: bool,
    /// The rule currently contributing, stamped onto every arm; see
    /// [`in_rule`](Self::in_rule).
    origin: &'static str,
}

impl Relation {
    /// Run `f` with every arm it contributes attributed to `origin`. One scope
    /// per call in [`Model::emit_relation`](crate::encode::Model::emit_relation),
    /// so `rules.rs` and `ext/` stay free of the string and cannot disagree
    /// with the figure about which rule they are.
    ///
    /// `origin` is printed verbatim into the model: `rule NBA` for a rule of
    /// the paper, `EXT(name)` for an extension, matching what the source is
    /// already labelled with.
    pub(crate) fn in_rule<T>(&mut self, origin: &'static str, f: impl FnOnce(&mut Self) -> T) -> T {
        let outer = std::mem::replace(&mut self.origin, origin);
        let out = f(self);
        self.origin = outer;
        out
    }

    /// Contribute one `case` arm to `slot`. See [`Prio`] for what the ladder
    /// means and when contribution order matters (it does not, within a
    /// level).
    pub(crate) fn arm(&mut self, slot: Slot, prio: Prio, guard: &str, value: &str) {
        self.arms.entry(slot).or_default().push(Arm {
            prio,
            guard: guard.to_string(),
            value: value.to_string(),
            origin: self.origin,
        });
    }

    /// One step's immediate write of `x(v)`: both rails under one guard, and
    /// `v` recorded in [`step_written`](Self::step_written). Every place a rule
    /// writes `x` goes through here, which is what makes that set complete.
    pub(crate) fn write_x(&mut self, name: &str, prio: Prio, guard: &str, val: &str, kwn: &str) {
        self.arm(Slot::Val(name.to_string()), prio, guard, val);
        self.arm(Slot::Kwn(name.to_string()), prio, guard, kwn);
        self.step_written.insert(name.to_string());
    }

    /// One step's queued write of `y(v)`: all three rails under one guard.
    /// `pending` is an expression, not a constant — a composed run contributes
    /// one arm for a whole run, and a path through it that branched away from
    /// the `<=` queued nothing.
    pub(crate) fn write_y(
        &mut self,
        name: &str,
        prio: Prio,
        guard: &str,
        val: &str,
        kwn: &str,
        pending: &str,
    ) {
        self.arm(Slot::NbaVal(name.to_string()), prio, guard, val);
        self.arm(Slot::NbaKwn(name.to_string()), prio, guard, kwn);
        self.arm(Slot::NbaPending(name.to_string()), prio, guard, pending);
    }

    /// Contribute one guard to a guard-only slot ([`Slot::Assert`],
    /// [`Slot::Seen`], [`Slot::Finish`], [`Slot::Eligible`]).
    pub(crate) fn gate(&mut self, slot: Slot, guard: &str) {
        self.arm(slot, Prio::Rule, guard, "");
    }

    /// Override `slot`'s `case` fallback. Only for a component that has no
    /// state to fall back *to*: a continuous assignment's `p$pc` is pinned at
    /// 1 because rule ContAssign has no program counter to advance.
    pub(crate) fn pin_default(&mut self, slot: Slot, value: &str) {
        self.defaults.insert(slot, value.to_string());
    }

    /// `slot`'s guards, in `Prio` then contribution order.
    pub(crate) fn guards(&self, slot: &Slot) -> Vec<String> {
        self.sorted(slot).into_iter().map(|a| a.guard).collect()
    }

    /// [`guards`](Self::guards), each with the rule that contributed it.
    fn noted_guards(&self, slot: &Slot) -> Vec<(String, &'static str)> {
        self.sorted(slot)
            .into_iter()
            .map(|a| (a.guard, a.origin))
            .collect()
    }

    fn sorted(&self, slot: &Slot) -> Vec<Arm> {
        let mut arms: Vec<Arm> = self.arms.get(slot).cloned().unwrap_or_default();
        // Stable, so equal-`Prio` arms keep contribution order.
        arms.sort_by_key(|a| a.prio);
        arms
    }

    /// `slot` as an SMV `case`, falling back to `state` unless a rule pinned
    /// something else. Every slot `case` is the right-hand side of a statement
    /// at indent 2, so that is the indent its arms hang off.
    fn case(&self, slot: &Slot, state: &str) -> String {
        let default = self.defaults.get(slot).map(String::as_str).unwrap_or(state);
        let arms: Vec<(String, String, &str)> = self
            .sorted(slot)
            .into_iter()
            .map(|a| (a.guard, a.value, a.origin))
            .collect();
        case_of_noted(&arms, default, SLOT_INDENT)
    }

    /// Flush the relation: `DEFINE`, then `INVAR`, then `ASSIGN`.
    ///
    /// Every section is emitted in `σ`'s own order — declared variables, then
    /// processes, then the globals — and within a section the order carries no
    /// meaning: a `DEFINE` is an equation, an `ASSIGN` is one assignment per
    /// variable, and an `INVAR` is a conjunction.
    ///
    /// Takes the model because only it knows what `σ`'s components are.
    pub(crate) fn render(&self, m: &Model) -> String {
        let mut defines = String::from("DEFINE\n");
        let mut assigns = String::from("ASSIGN\n");
        defines.push_str(&self.defines);

        // `x(v)` and `y(v)`, in declaration order.
        emit!(defines, "  -- x(v) and y(v): the post-state of each name");
        for (name, _) in &m.vars {
            let mu = mangle(name);
            if m.free.contains(name) {
                // The environment is not a rule. A free input's post-state
                // is its own unconstrained `VAR`, and nothing writes its `y`.
                emit!(defines, "  {mu}$new_val := {mu}$drv_val;");
                emit!(defines, "  {mu}$new_kwn := {mu}$drv_kwn;");
                continue;
            }
            let step_val = self.case(&Slot::Val(name.clone()), &format!("{mu}$val"));
            let step_kwn = self.case(&Slot::Kwn(name.clone()), &format!("{mu}$kwn"));
            // EXT(fuse): the `if` arm and its `$step_*` layer only.
            if self.fused {
                emit!(defines, "  {mu}$step_val := {step_val};");
                emit!(defines, "  {mu}$step_kwn := {step_kwn};");
                // Rule NBA applied to the intermediate state's `y`.
                for suffix in ["val", "kwn"] {
                    emit!(
                        defines,
                        "  {mu}$new_{suffix} := {};",
                        case_of_noted(
                            &[(
                                format!("fuse_nba & {mu}$nba_step_pending"),
                                format!("{mu}$nba_step_{suffix}"),
                                "rule NBA absorbed by EXT(fuse)",
                            )],
                            &format!("{mu}$step_{suffix}"),
                            SLOT_INDENT,
                        )
                    );
                }
            } else {
                emit!(defines, "  {mu}$new_val := {step_val};");
                emit!(defines, "  {mu}$new_kwn := {step_kwn};");
            }

            let nval = self.case(&Slot::NbaVal(name.clone()), &format!("{mu}$nba_val"));
            let nkwn = self.case(&Slot::NbaKwn(name.clone()), &format!("{mu}$nba_kwn"));
            let npen = self.case(
                &Slot::NbaPending(name.clone()),
                &format!("{mu}$nba_pending"),
            );
            // EXT(fuse): the `if` arm only.
            if self.fused {
                // `y` after the step alone: what the fold's commit reads, and
                // what `nba_pending_step` tests rule NBA's premise on.
                emit!(defines, "  {mu}$nba_step_val := {nval};");
                emit!(defines, "  {mu}$nba_step_kwn := {nkwn};");
                emit!(defines, "  {mu}$nba_step_pending := {npen};");
                emit!(defines, "  {mu}$nba_new_val := {mu}$nba_step_val;");
                emit!(defines, "  {mu}$nba_new_kwn := {mu}$nba_step_kwn;");
                // The fold commits the whole of `y`, so it empties it: the same
                // `sched = nba : FALSE` flush, one layer later.
                emit!(
                    defines,
                    "  {mu}$nba_new_pending := {};",
                    case_of_noted(
                        &[(
                            "fuse_nba".to_string(),
                            "FALSE".to_string(),
                            "rule NBA absorbed by EXT(fuse)",
                        )],
                        &format!("{mu}$nba_step_pending"),
                        SLOT_INDENT,
                    )
                );
            } else {
                emit!(defines, "  {mu}$nba_new_val := {nval};");
                emit!(defines, "  {mu}$nba_new_kwn := {nkwn};");
                emit!(defines, "  {mu}$nba_new_pending := {npen};");
            }
        }

        // `s(p)`, in process order.
        emit!(defines, "  -- s(p): status, position and deadline");
        emit!(assigns, "  -- s(p): status, position and deadline");
        for i in 0..m.procs.len() {
            emit!(
                defines,
                "  p{i}$base_flag := {};",
                self.case(&Slot::StepFlag(i), &format!("p{i}$flag"))
            );
            emit!(
                assigns,
                "  next(p{i}$flag) := {};",
                self.case(&Slot::Flag(i), &format!("p{i}$base_flag"))
            );
            let pc = self.case(&Slot::Pc(i), &format!("p{i}$pc"));
            let dl = self.case(&Slot::Deadline(i), &format!("p{i}$deadline"));
            // EXT(fuse): the `if` arm only. Hoisted to `DEFINE`s because the
            // NBA fold reads them — its premise tests the deadline the step
            // leaves, its wake predicate the position it leaves.
            if self.fused {
                emit!(defines, "  p{i}$base_pc := {pc};");
                emit!(defines, "  p{i}$base_deadline := {dl};");
                emit!(assigns, "  next(p{i}$pc) := p{i}$base_pc;");
                emit!(assigns, "  next(p{i}$deadline) := p{i}$base_deadline;");
            } else {
                emit!(assigns, "  next(p{i}$pc) := {pc};");
                emit!(assigns, "  next(p{i}$deadline) := {dl};");
            }
        }

        // `t`. EXT(relative-time): no clock to advance, so no `t$new` — the
        // countdowns are `p{i}$deadline`, written above like any other
        // per-process parameter.
        if m.time.has_absolute_clock() {
            emit!(defines, "  -- t");
            emit!(defines, "  t$new := {};", self.case(&Slot::Time, "t"));
        }

        // Publishing `x` and `y`, and the trace-only `prev` snapshot.
        emit!(assigns, "  -- x(v), y(v) published; `prev` is trace-only");
        for (name, _) in &m.vars {
            let mu = mangle(name);
            emit!(assigns, "  next({mu}$val) := {mu}$new_val;");
            emit!(assigns, "  next({mu}$kwn) := {mu}$new_kwn;");
            emit!(assigns, "  next({mu}$prev_val) := {mu}$val;");
            emit!(assigns, "  next({mu}$prev_kwn) := {mu}$kwn;");
            if m.free.contains(name) {
                // No rule writes a free input's NBA slot; keep it inert.
                emit!(assigns, "  next({mu}$nba_val) := {mu}$nba_val;");
                emit!(assigns, "  next({mu}$nba_kwn) := {mu}$nba_kwn;");
                emit!(assigns, "  next({mu}$nba_pending) := FALSE;");
            } else {
                emit!(assigns, "  next({mu}$nba_val) := {mu}$nba_new_val;");
                emit!(assigns, "  next({mu}$nba_kwn) := {mu}$nba_new_kwn;");
                emit!(assigns, "  next({mu}$nba_pending) := {mu}$nba_new_pending;");
            }
        }

        // `t`, and the two accumulators. EXT(relative-time) substitutes the
        // monotone `t$moved` ghost for the clock: same question, no magnitude.
        emit!(assigns, "  -- t, and the accumulators a and seen");
        if m.time.has_absolute_clock() {
            emit!(assigns, "  next(t) := t$new;");
        } else {
            emit!(
                assigns,
                "  next(t$moved) := (t$moved | (sched = time & t$delayed_any));"
            );
        }
        emit!(
            assigns,
            "  next(a) := (a | {});",
            any_of(&self.guards(&Slot::Assert))
        );
        emit!(
            assigns,
            "  next(seen) := (seen | {});",
            any_of(&self.guards(&Slot::Seen))
        );
        assigns.push_str(&self.assigns);

        // The scheduler's premises, one conjunct per line so each can name the
        // rule that requires it. A trailing comment after the `&` is lexical,
        // so the conjunction continues onto the next line unharmed.
        let gates = self.noted_guards(&Slot::Eligible);
        // A design with no scheduler action at all constrains nothing; an
        // `INVAR` header with no conjunct under it is a syntax error.
        let mut invar = match gates.is_empty() {
            true => String::new(),
            false => String::from("INVAR\n"),
        };
        for (k, (guard, origin)) in gates.iter().enumerate() {
            let tail = match k + 1 == gates.len() {
                true => ";",
                false => " &",
            };
            let note = match origin.is_empty() {
                true => String::new(),
                false => format!(" -- {origin}"),
            };
            emit!(invar, "  {guard}{tail}{note}");
        }
        format!("{defines}{invar}{assigns}")
    }
}
