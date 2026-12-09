//! Flattening a procedural body into numbered [`Instr`] positions.

use super::*;

/// One event-expression item of a `waiting_{i,ee}` status.
#[derive(Debug, Clone)]
pub(crate) enum Trig<'a> {
    /// An `( event ... )` item straight from the IR.
    Item {
        edge: &'a Edge,
        expr: &'a Expression,
    },
    /// A sensitivity derived by the encoder: `always_comb`'s missing `ee`,
    /// which is level-sensitivity on every name the body reads.
    Level(String),
}

/// One position of a flattened procedural body. Positions are
/// 1-indexed; `next == 0` marks the end of the body.
#[derive(Debug)]
pub(crate) enum Instr<'a> {
    Noop {
        next: usize,
    },
    /// `v = e`: the effect is immediately visible.
    Blocking {
        lhs: &'a Expression,
        rhs: &'a Expression,
        next: usize,
    },
    /// `v <= e`: queued into `y`.
    NonBlocking {
        lhs: &'a Expression,
        rhs: &'a Expression,
        next: usize,
    },
    Assert {
        cond: &'a Expression,
        next: usize,
    },
    Branch {
        cond: &'a Expression,
        then_pc: usize,
        else_pc: usize,
    },
    /// `@(ee) S'`: parks in `waiting_{next, ee}`.
    Wait {
        items: Vec<Trig<'a>>,
        next: usize,
    },
    /// `#d S'`: parks in `delay_{next, (t + d)}`.
    Delay {
        /// The amount, when it is a constant. `None` for a computed `#d`,
        /// which only EXT(relative-time) can hold — see
        /// [`Model::delay_deadline`].
        ticks: Option<usize>,
        time: &'a Expression,
        next: usize,
    },
    // EXT(finish)
    /// `$finish`: the global halt. Has no successor at all; it is a
    /// terminator like [`Instr::Branch`] is a fork, so it carries no `next`
    /// and every consumer of one names it explicitly. What makes it global
    /// rather than a per-process sink is [`Model::emit_relation`]'s
    /// `finishing`, which puts all processes in `finished` and empties `y`.
    Finish,
}

/// The `next` field shared by every non-`Branch` `Instr` variant, matched
/// once and reused by both `Instr::successor` (reads it) and
/// `Flattener::patch` (writes it), so the variant list can't drift between them.
macro_rules! instr_next {
    ($e:expr) => {
        match $e {
            Instr::Noop { next }
            | Instr::Blocking { next, .. }
            | Instr::NonBlocking { next, .. }
            | Instr::Assert { next, .. }
            | Instr::Wait { next, .. }
            | Instr::Delay { next, .. } => Some(next),
            // EXT(finish): the `Finish` alternative only.
            // A branch's successors are both non-zero by construction; a
            // `Finish` has none at all.
            Instr::Branch { .. } | Instr::Finish => None,
        }
    };
}

impl Instr<'_> {
    pub(crate) fn successor(&self) -> usize {
        match instr_next!(self) {
            Some(next) => *next,
            None => usize::MAX,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProcKind {
    /// `l : assign v = e;`: status in {ready, waiting}.
    ContAssign,
    /// `l : always @(ee) S;`: pc resets to 1 at the end of the body.
    Always,
    /// `l : always_comb S;`: an `always` whose `ee` the IR does not carry —
    /// the block kind *is* the sensitivity declaration, so [`Model::flatten`]
    /// synthesises the wait rather than reading one.
    Comb,
    /// `l : initial S;`: goes permanently `finished`.
    Initial,
}

/// One process `p_l`, with its body already flattened to positions.
pub(crate) struct ProcInfo<'a> {
    pub(crate) kind: ProcKind,
    /// Empty for a continuous assignment.
    pub(crate) body: Vec<Instr<'a>>,
    /// `(v, e)` of a continuous assignment.
    pub(crate) cont: Option<(&'a Expression, &'a Expression)>,
    /// Names read by a continuous assignment's right-hand side: its wake
    /// condition.
    pub(crate) reads: BTreeSet<String>,
    // EXT(atomic) — this field and the three below it. All four are empty for a
    // process carrying no set, which is what makes them subtractable.
    /// This process's validated `( atomic ... )` sets (`Atomic_l`),
    /// empty for a process with none. Populated and checked in `Model::build`
    /// and consumed by [`emit_atomic_chain`](Model::emit_atomic_chain).
    pub(crate) atomic: Vec<AtomicRun>,
    /// Firing positions of this process's merged sets, and the in-run graph
    /// over the positions they reach. Both are derived from `atomic` in a
    /// post-pass of `Model::build` once every set of the process is known,
    /// since a run can end inside a sibling set, so neither is a per-set
    /// property. Empty for a process carrying no set.
    pub(crate) atomic_entries: BTreeSet<usize>,
    pub(crate) atomic_chain: AtomicChain,
    /// The names those runs can write, split immediate / queued, derived in
    /// the same post-pass. It is what the consumers of the composed
    /// transition read: `collect_writes` gives a name an atomic arm only if
    /// the run can write it, while inside the chain a read resolves against
    /// its reaching definition instead ([`StagedDefs`]). Empty for a
    /// process carrying no set.
    pub(crate) atomic_writes: Rc<StagedWrites>,
    // EXT(bundled)
    /// Index into [`Model::bundles`] of the `( bundled ... )` set this
    /// process belongs to (`Bundled`), `None` for a process in none.
    /// Only a [`ProcKind::ContAssign`] can carry one, and membership
    /// replaces this process' own `sched` value, see
    /// [`sched_of`](Model::sched_of).
    pub(crate) bundle: Option<usize>,
}

/// One validated `Atomic_l` set together with its stage bound: the maximum
/// number of `step_{l,i}` applications `step*_{l,A}` needs for any firing
/// position in the set.
///
/// The chain is indexed by position rather than by step count, so this is not
/// the number of stages anything unrolls; it is the run's depth, the thing
/// `( atomic ... )` buys back from BMC, and what [`atomic_stage_bound`]
/// refuses a cycle in.
// EXT(atomic)
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AtomicRun {
    pub(crate) positions: BTreeSet<usize>,
    pub(crate) stages: usize,
}

impl<'a> ProcInfo<'a> {
    /// `l : assign v = e`: no body, and the read set that is its wake
    /// condition.
    pub(crate) fn cont_assign(left: &'a Expression, right: &'a Expression) -> Self {
        let mut reads = BTreeSet::new();
        expr_reads(right, &mut reads);
        Self {
            kind: ProcKind::ContAssign,
            body: Vec::new(),
            cont: Some((left, right)),
            reads,
            ..Self::blank()
        }
    }

    /// An `initial` or an `always` of any flavour: a flattened body, and no
    /// continuous assignment to read from.
    pub(crate) fn procedural(kind: ProcKind, body: Vec<Instr<'a>>) -> Self {
        Self {
            kind,
            body,
            ..Self::blank()
        }
    }

    /// The fields `resolve_atomics` / `resolve_bundles` fill in later. Every
    /// one is empty for a process carrying no set, which is what makes
    /// `EXT(atomic)` and `EXT(bundled)` subtractable — and why they are the
    /// same five values whichever kind of block is being built.
    ///
    /// Not a `Default` impl: [`ProcKind`] has no meaningful default, and one
    /// invented for the derive could be read as a real process kind.
    fn blank() -> Self {
        Self {
            kind: ProcKind::ContAssign,
            body: Vec::new(),
            cont: None,
            reads: BTreeSet::new(),
            atomic: Vec::new(),
            atomic_entries: BTreeSet::new(),
            atomic_chain: AtomicChain::default(),
            atomic_writes: Rc::default(),
            bundle: None,
        }
    }

    // EXT(atomic) — this method and [`atomic_entries`](Self::atomic_entries).
    /// Every position covered by some `( atomic ... )` set of this process.
    ///
    /// The sets are merged into one staged chain rather than one chain each,
    /// sound because `Atomic_l`'s elements are pairwise disjoint and
    /// `step*_{l,A}` ends the run the moment a successor lies outside its
    /// set, so membership is unambiguous per position and the chain's stage
    /// count is the max over the sets, not their sum.
    pub(crate) fn atomic_positions(&self) -> BTreeSet<usize> {
        self.atomic
            .iter()
            .flat_map(|r| r.positions.iter().copied())
            .collect()
    }

    /// The positions this process can be parked at with a set's run still
    /// ahead of it: `step*_{l,A}`'s possible firing positions, and so the
    /// only positions stage 0 has to consider.
    ///
    /// See [`atomic_entry_positions`] for how it is derived and why the
    /// derivation is safe.
    pub(crate) fn atomic_entries(&self) -> &BTreeSet<usize> {
        &self.atomic_entries
    }

    /// Size of the `p$pc` domain (`1..pc_bound`). Never below 2: nuXmv folds
    /// a single-value variable into a constant and then rejects the whole
    /// model at the first `next(p0$pc) := ...` assignment. Position 2 is
    /// simply unreachable when the body is that short.
    pub(crate) fn pc_bound(&self) -> usize {
        self.body.len().max(2)
    }
}

/// Flattens a [`Statement`] tree into a straight-line, 1-indexed [`Instr`] list.
pub(crate) struct Flattener<'a> {
    pub(crate) instrs: Vec<Instr<'a>>,
}

impl<'a> Flattener<'a> {
    pub(crate) fn new() -> Self {
        Flattener { instrs: Vec::new() }
    }

    /// Push an instruction, returning its 0-based slot.
    pub(crate) fn push(&mut self, i: Instr<'a>) -> usize {
        self.instrs.push(i);
        self.instrs.len() - 1
    }

    /// Point every hole in `holes` at position `to`.
    pub(crate) fn patch(&mut self, holes: &[usize], to: usize) {
        for &h in holes {
            match instr_next!(&mut self.instrs[h]) {
                Some(next) => *next = to,
                None => unreachable!("neither a branch nor a finish is ever an exit hole"),
            }
        }
    }

    /// Place `s`, returning `(entry position, exit holes)`. Positions are
    /// allocated in source order, so the first statement placed gets position 1.
    pub(crate) fn place(&mut self, s: &'a Statement) -> Result<(usize, Vec<usize>), EncodeError> {
        Ok(match s {
            Statement::Skip => {
                let i = self.push(Instr::Noop { next: 0 });
                (i + 1, vec![i])
            }
            // EXT(finish) — this arm and the refusal below it.
            // `( finish )` is a terminator: it returns no exit hole, so
            // whatever the enclosing `ls` places after it is allocated a
            // position (numbering stays source-order, which `( atomic ... )`
            // indexes into) but nothing ever branches to it. Dead code after
            // `$finish` is exactly what it is in a simulator.
            Statement::Finish => {
                let i = self.push(Instr::Finish);
                (i + 1, Vec::new())
            }
            // The old spelling. Collapsing it to a noop, which is what the
            // `( call ... )` arm below would do, walks straight past the end
            // of the simulation, so it is refused rather than accepted
            // silently wrong.
            Statement::Call { name, .. } if name == "finish" => {
                return Err(EncodeError::Unsupported(
                    "`( call finish )`: `$finish` is the statement `( finish )`".to_string(),
                ));
            }
            // `$display` & co: no side-effect model in the IR, so a noop.
            Statement::Call { .. } => {
                let i = self.push(Instr::Noop { next: 0 });
                (i + 1, vec![i])
            }
            Statement::Assertion(cond) => {
                let i = self.push(Instr::Assert { cond, next: 0 });
                (i + 1, vec![i])
            }
            Statement::BlockingAssign { left, right } => {
                let i = self.push(Instr::Blocking {
                    lhs: left,
                    rhs: right,
                    next: 0,
                });
                (i + 1, vec![i])
            }
            Statement::NonBlockingAssign { left, right } => {
                let i = self.push(Instr::NonBlocking {
                    lhs: left,
                    rhs: right,
                    next: 0,
                });
                (i + 1, vec![i])
            }
            Statement::IfThenElse {
                cond,
                then_branch,
                else_branch,
            } => {
                let i = self.push(Instr::Branch {
                    cond,
                    then_pc: 0,
                    else_pc: 0,
                });
                let (then_entry, mut holes) = self.place(then_branch)?;
                let (else_entry, else_holes) = self.place(else_branch)?;
                if let Instr::Branch {
                    then_pc, else_pc, ..
                } = &mut self.instrs[i]
                {
                    *then_pc = then_entry;
                    *else_pc = else_entry;
                }
                holes.extend(else_holes);
                (i + 1, holes)
            }
            Statement::Delay { time, stmt } => {
                // A non-constant amount is not a refusal here: §9.4.1 makes the
                // amount an ordinary expression, and the position graph only
                // needs to know that this position delays. What it costs is
                // recorded where the deadline is written.
                let i = self.push(Instr::Delay {
                    ticks: const_index(time),
                    time,
                    next: 0,
                });
                let (entry, holes) = self.place(stmt)?;
                self.patch(&[i], entry);
                (i + 1, holes)
            }
            Statement::Event { items, stmt } => {
                let trigs = items
                    .iter()
                    .map(|it| Trig::Item {
                        edge: &it.edge,
                        expr: &it.expr,
                    })
                    .collect();
                let i = self.push(Instr::Wait {
                    items: trigs,
                    next: 0,
                });
                let (entry, holes) = self.place(stmt)?;
                self.patch(&[i], entry);
                (i + 1, holes)
            }
            // The three loop heads, and the only producers of a backward
            // edge in the position graph. Each is built from instructions
            // that already exist: a loop is a `next` that points at a
            // position already placed, so every consumer of `Instr` keeps
            // working unchanged, and what has to be re-checked is every walk
            // of the graph, none of which may assume acyclicity.
            //
            // Interleaving falls out of that: each position is its own
            // `step_{l,i}`, so another process may be scheduled between the
            // guard and the body, between two body statements, and between
            // the body and the next guard. An `( atomic ... )` set is what
            // narrows it, and a set spanning a back edge is refused.
            Statement::While { cond, body } => {
                let head = self.push(Instr::Branch {
                    cond,
                    then_pc: 0,
                    else_pc: 0,
                });
                let (body_entry, body_holes) = self.place(body)?;
                // the back edge: every way out of the body re-tests the guard
                self.patch(&body_holes, head + 1);
                // The loop's exit, and the same position an else-less `( if
                // c S )` already spends on its synthesised `Skip`, which is
                // what keeps the two position counts in step.
                let exit = self.push(Instr::Noop { next: 0 });
                if let Instr::Branch {
                    then_pc, else_pc, ..
                } = &mut self.instrs[head]
                {
                    *then_pc = body_entry;
                    *else_pc = exit + 1;
                }
                (head + 1, vec![exit])
            }
            // 12.7.5. The entry is the body and the guard sits after it; the
            // body is placed once, never duplicated into `S ; while (e) S`.
            Statement::DoWhile { cond, body } => {
                let (body_entry, body_holes) = self.place(body)?;
                let test = self.push(Instr::Branch {
                    cond,
                    then_pc: body_entry,
                    else_pc: 0,
                });
                self.patch(&body_holes, test + 1);
                let exit = self.push(Instr::Noop { next: 0 });
                if let Instr::Branch { else_pc, .. } = &mut self.instrs[test] {
                    *else_pc = exit + 1;
                }
                (body_entry, vec![exit])
            }
            // No guard and no exit: control that enters never leaves, so this
            // returns no exit hole at all, exactly as `Instr::Finish` does.
            // Anything the enclosing `ls` places after it is allocated a
            // position but nothing ever branches to it: dead code after
            // `forever` is dead in a simulator too.
            //
            // A body with no delay or event control is a zero-delay spin: the
            // process is permanently ready and time never advances. sv2vs
            // warns at the source, where the block can be named.
            Statement::Forever { body } => {
                let (entry, holes) = self.place(body)?;
                self.patch(&holes, entry);
                (entry, Vec::new())
            }
            Statement::List(ss) => {
                if ss.is_empty() {
                    let i = self.push(Instr::Noop { next: 0 });
                    return Ok((i + 1, vec![i]));
                }
                let (entry, mut holes) = self.place(&ss[0])?;
                for s in &ss[1..] {
                    let (e, h) = self.place(s)?;
                    self.patch(&holes, e);
                    holes = h;
                }
                (entry, holes)
            }
        })
    }
}
