//! The prepared design: what `Model::build` makes of the IR, and the driver
//! that turns it into the micro-step transition relation.
//!
//! | here | what it is |
//! |---|---|
//! | [`Model`] | every design-wide fact the emitters read, resolved once |
//! | [`Model::build_within`] | the IR walked into that, refusing what it cannot represent |
//! | [`Model::emit_relation`] | the driver: the rule figure in reading order, then [`Relation::render`] |
//! | assignment targets, triggering | `upd_v`'s two halves at word level — what a write lands on, and `trigger(ee, σ, σ')` |
//! | `model/state.rs` | `σ` and `σ₀`: the `VAR` and `INIT` blocks |
//! | `model/validate.rs` | well-formedness of the `( atomic ... )` / `( bundled ... )` trailers |
//!
//! The rules themselves are `rules.rs`, and what is not a rule is `ext/`.

mod state;
mod validate;

use super::*;
use validate::{resolve_atomics, resolve_bundles};

/// The `p$flag` status sink: a body that has run off its end, and what the
/// per-position `case` of [`Model::step_flag_at`] falls back to.
pub(crate) const FINISHED: &str = "finished";

/// The whole design, prepared for emission.
pub(crate) struct Model<'a> {
    pub(crate) design: &'a Design,
    pub(crate) procs: Vec<ProcInfo<'a>>,
    /// Every state-carrying name and its width, `declared` then `inputs`.
    pub(crate) vars: Vec<(String, usize)>,
    /// Names that are free `( inputs )`: chosen by the model checker in every
    /// transition, so never written by a rule.
    pub(crate) free: BTreeSet<String>,
    pub(crate) cur: ExprCtx,
    pub(crate) new: ExprCtx,
    /// Largest `#d` in the design, so `p$deadline` gets a sound finite domain.
    pub(crate) max_delay: usize,
    /// Bound on `t` for this design: [`TIME_BOUND`] raised to the longest
    /// delay chain any one process can schedule, so a stimulus that runs to
    /// t = 85 gets a clock that counts to 85.
    pub(crate) time_bound: usize,
    // EXT(bundled)
    /// The validated `( bundled ... )` sets (`Bundled`), each as the
    /// process indices of its members. One `sched` value per set, not per
    /// member (see [`sched_of`](Self::sched_of)).
    pub(crate) bundles: Vec<Vec<usize>>,
    /// The instantiation of `<_σ` this model is encoded at.
    /// Reaches exactly one place: the eligibility `INVAR`.
    pub(crate) order: SchedOrder,
    // EXT(jump-to-deadline): the `JumpToDeadline` value only.
    /// How rule Time advances `t`. Reaches exactly one place: the `t$new`
    /// `DEFINE`.
    pub(crate) time: TimeRule,
    // EXT(fuse)
    /// Whether a quiescing step absorbs rule NBA. Reaches exactly one place:
    /// [`emit_relation`](Self::emit_relation), where it splits the post-state
    /// into a step half and a commit half.
    pub(crate) fuse: Fusion,
    // EXT(comb-start): the `AfterProceduresStarted` value only.
    /// When an `always_comb` may take its time-zero trigger. Reaches two
    /// places: the `p{i}$started` ghosts and the eligibility `INVAR`.
    pub(crate) comb_start: CombStart,
}

impl<'a> Model<'a> {
    /// Build the model: flatten every body, then resolve and validate the two
    /// scheduling-restriction trailers against it. `( atomic ... )` is rule
    /// Always' as a composed transition
    /// ([`emit_atomic_chain`](Self::emit_atomic_chain)); `( bundled ... )` is
    /// rule ContAssign' as one shared `sched` value per set. A set that cannot
    /// be encoded faithfully (a divergent atomic run, an order-dependent
    /// bundle) is refused here.
    ///
    /// At [`EncodeOptions::default`]; see [`build_with`](Self::build_with).
    pub(crate) fn build(design: &'a Design) -> Result<Self, EncodeError> {
        Self::build_with(design, EncodeOptions::default())
    }

    /// [`build`](Self::build) at a chosen [`EncodeOptions`]. Neither knob
    /// changes anything structural: `order` strengthens the eligibility
    /// `INVAR`, `time` is one `DEFINE`.
    pub(crate) fn build_with(design: &'a Design, opts: EncodeOptions) -> Result<Self, EncodeError> {
        Self::build_within(design, opts, atomic_chain_budget())
    }

    /// [`build_with`](Self::build_with) at an explicit atomic-chain budget, so
    /// [`atomic_chain_sizes`] can measure a design the default would refuse.
    pub(crate) fn build_within(
        design: &'a Design,
        opts: EncodeOptions,
        budget: usize,
    ) -> Result<Self, EncodeError> {
        let EncodeOptions {
            order,
            divisors,
            time,
            fuse,
            comb_start,
            xz,
        } = opts;
        let mut vars = Vec::new();
        let mut seen = BTreeSet::new();
        for v in design.declared.iter().chain(design.inputs.iter()) {
            if seen.insert(base_name(v).to_string()) {
                vars.push((base_name(v).to_string(), word_width(v)));
            }
        }
        let declared: BTreeSet<&str> = design.declared.iter().map(base_name).collect();
        let free = design
            .inputs
            .iter()
            .map(base_name)
            .filter(|n| !declared.contains(n))
            .map(str::to_string)
            .collect();

        let cur = ExprCtx::new(design).with_divisors(divisors).with_xz(xz);
        let mut procs = Vec::new();
        let mut max_delay = 0;
        let mut time_bound = TIME_BOUND;
        for block in &design.blocks {
            // What the three block kinds actually differ by, and nothing else:
            // the five `( atomic ... )` / `( bundled ... )` fields are the same
            // empty values in all three and are filled in by `resolve_atomics`
            // / `resolve_bundles` below.
            procs.push(match block {
                Block::ContAssign { left, right, .. } => ProcInfo::cont_assign(left, right),
                Block::Initial { stmt, .. } => {
                    ProcInfo::procedural(ProcKind::Initial, Self::flatten(stmt, ProcKind::Initial)?)
                }
                Block::Procedural { stmt, kind, .. } => {
                    // The declared kind is the semantics carrier; `always_comb`
                    // is the one flavour whose sensitivity list is not in the IR.
                    let pk = match kind {
                        ProceduralKind::AlwaysComb => ProcKind::Comb,
                        _ => ProcKind::Always,
                    };
                    ProcInfo::procedural(pk, Self::flatten(stmt, pk)?)
                }
            });
            // `max_delay` sizes one `#d`; `chain` sizes the whole stimulus.
            // Summing every delay in the body over-approximates the furthest
            // time this process can schedule (branches never add time); too
            // small a bound parks a process on a deadline that never arrives.
            //
            // A computed `#d` contributes the largest value its word can hold:
            // the deadline word must be wide enough for any amount the
            // expression can produce, or the countdown is truncated, and the
            // same figure is EXT(relative-time)'s fold seed, which may not sit
            // below a live countdown.
            let mut chain = 0usize;
            for i in procs.last().expect("just pushed").body.iter() {
                if let Instr::Delay { ticks, time, .. } = i {
                    let d = match ticks {
                        Some(t) => *t,
                        None => max_value(emit_expr(time, &cur)?.width),
                    };
                    max_delay = max_delay.max(d);
                    chain = chain.saturating_add(d);
                }
            }
            time_bound = time_bound.max(chain);
        }

        // The two scheduling-restriction trailers, resolved and validated
        // against the flattened bodies they name. Both are refusals, not
        // encodings; see `model/validate.rs`.
        resolve_atomics(design, &mut procs, budget)?;
        let bundles = resolve_bundles(design, &mut procs)?;

        let new = cur.clone().with_view(RailView::New);
        Ok(Model {
            design,
            procs,
            vars,
            free,
            cur,
            new,
            max_delay,
            time_bound,
            bundles,
            order,
            time,
            fuse,
            comb_start,
        })
    }

    /// Flatten one procedural body and close its exits.
    pub(crate) fn flatten(
        stmt: &'a Statement,
        kind: ProcKind,
    ) -> Result<Vec<Instr<'a>>, EncodeError> {
        let mut f = Flattener::new();
        let (entry, exits) = f.place(stmt)?;
        debug_assert_eq!(entry, 1, "the first placed statement owns position 1");

        if kind == ProcKind::Comb {
            // `always_comb`: synthesise the `ee` the IR does not carry and put
            // it after the body, so the block runs once at time 0 and then
            // re-runs whenever a name it reads changes.
            let mut reads = BTreeSet::new();
            stmt_reads(stmt, &mut reads);
            let items = reads.into_iter().map(Trig::Level).collect();
            let wait = f.push(Instr::Wait { items, next: 1 });
            f.patch(&exits, wait + 1);
        } else {
            // `always`: back to position 1 (the event control, if any).
            // `initial`: 0, the `finished` sentinel.
            let end = match kind {
                ProcKind::Initial => 0,
                _ => 1,
            };
            f.patch(&exits, end);
        }
        Ok(f.instrs)
    }

    pub(crate) fn width_of(&self, name: &str) -> Result<usize, EncodeError> {
        self.cur
            .width_of(name)
            .ok_or_else(|| EncodeError::Expr(ExprError::UnknownVariable(name.to_string())))
    }

    // Assignment targets
    //
    // EXT(words) — this section. The paper's `upd_v(e, σ)` writes a whole
    // scalar `v`, so it has no notion of a target narrower than the variable:
    // part-select splicing, concatenation targets and the masks they need all
    // exist because a value is a word here.

    /// Width an assignment target consumes from its right-hand side.
    pub(crate) fn target_width(&self, e: &Expression) -> Result<usize, EncodeError> {
        match e {
            Expression::Var(n) => self.width_of(n),
            Expression::Select { min, max, .. } => {
                let (Some(a), Some(b)) = (const_index(min), const_index(max)) else {
                    // A run-time position still has a constant width (11.5.1).
                    return dyn_span(min, max).map(|(_, w)| w).ok_or_else(|| {
                        EncodeError::Unsupported(
                            "part-select assignment target with neither constant bounds \
                             nor a constant width"
                                .to_string(),
                        )
                    });
                };
                Ok(a.max(b) - a.min(b) + 1)
            }
            // 11.4.12.1 on the write side, mirroring `lower_operand`: a member
            // of no bits consumes none of the right-hand side. Zero is a legal
            // width for a *member*; the whole target having none is refused by
            // the caller, since `DualRail::fit` has nothing to fit to.
            Expression::Concat(items) => items
                .iter()
                .try_fold(0, |acc, i| self.target_width(i).map(|w| acc + w)),
            _ => Err(EncodeError::Unsupported(
                "assignment target is neither a variable, a part-select nor a concatenation"
                    .to_string(),
            )),
        }
    }

    /// The word a masked write splices into: the current value for an
    /// immediate write, the pending NBA slot (falling back to current) for a
    /// queued one, so the same mask applies to the `y` slot and not to `x`.
    /// `ctx` lets a [`Staged`](RailView::Staged) part-select splice read the
    /// staged base instead of the live state; the `nba` case reuses
    /// [`view_prefix`] so its names follow the same staging rule.
    ///
    /// The two halves resolve separately: a run that only queues `name` stages
    /// its `$nba_*` rails, and the `TRUE :` arm then has to name the live
    /// `$val`, which is the copy the run never wrote.
    pub(crate) fn base_rails(&self, name: &str, nba: bool, ctx: &ExprCtx) -> (String, String) {
        let m = mangle(name);
        let staged = ctx.staged();
        if nba {
            let q = view_prefix(ctx.view, &m, staged, Rail::Nba);
            let v = view_prefix(ctx.view, &m, staged, Rail::Val);
            (
                format!("(case {q}$nba_pending : {q}$nba_val; TRUE : {v}$val; esac)"),
                format!("(case {q}$nba_pending : {q}$nba_kwn; TRUE : {v}$kwn; esac)"),
            )
        } else {
            view_rails(ctx.view, &m, staged)
        }
    }

    /// Refuse a write to something the IR declared a free input.
    fn writable(&self, n: &str) -> Result<(), EncodeError> {
        if self.free.contains(n) {
            return Err(EncodeError::Unsupported(format!(
                "assignment to `{n}`, which the IR lists as a free input"
            )));
        }
        Ok(())
    }

    /// A constant part-select target flattened onto the variable underneath:
    /// right-hand-side position `j` writes variable bit `j + off`, for `j` in
    /// `0..=top`. `None` for a window wholly outside what encloses it — 11.5.1
    /// drops those bits rather than refusing.
    ///
    /// Nesting is the write-side mirror of [`lower_select`], which slices the
    /// *lowered* inner word: an outer window is read positionally off the inner
    /// one, so it shifts up by the inner window's low bit and is clipped to the
    /// inner window's top. Clipping against the variable width alone would let
    /// `( select 7 0 ( select 7 4 w ) )` reach `w[11]`.
    fn flat_target(&self, e: &Expression) -> Result<(String, Option<Window>), EncodeError> {
        match e {
            Expression::Var(n) => {
                let w = self.width_of(n)?;
                Ok((n.clone(), (w > 0).then(|| Window { off: 0, top: w - 1 })))
            }
            Expression::Select { min, max, value } => {
                let (Some(a), Some(b)) = (const_index(min), const_index(max)) else {
                    return Err(EncodeError::Unsupported(
                        if is_static(min) && is_static(max) {
                            bad_select_bound(min, max)
                        } else {
                            "run-time part-select inside an assignment target".to_string()
                        },
                    ));
                };
                let (lo, hi) = (a.min(b), a.max(b));
                let (n, inner) = self.flat_target(value)?;
                let win = inner.filter(|w| w.top >= lo).map(|w| Window {
                    off: w.off + lo,
                    top: (w.top - lo).min(hi - lo),
                });
                Ok((n, win))
            }
            _ => Err(EncodeError::Unsupported(
                "part-select of a non-variable as an assignment target".to_string(),
            )),
        }
    }

    /// Lower one assignment into per-variable whole-word values. A plain
    /// variable target takes the fitted right-hand side; a part-select splices
    /// into the target word; a concatenation is split into one masked write
    /// per member, all in the same micro-step. A part-select at a run-time
    /// position splices through a mask ([`dyn_target`](Self::dyn_target)).
    pub(crate) fn targets(
        &self,
        lhs: &Expression,
        src: &DualRail,
        nba: bool,
        ctx: &ExprCtx,
        out: &mut Vec<(String, String, String)>,
    ) -> Result<(), EncodeError> {
        self.targets_into(lhs, src, nba, ctx, out, &mut BTreeMap::new())
    }

    /// [`targets`](Self::targets) threading `written`: the variable bits each
    /// rail has already taken from earlier members of the same concatenation
    /// target. A member splices into what those members wrote rather than into
    /// the base, so `{q[0], q[1]}` composes into one rail write instead of two
    /// that clobber each other; overlapping windows have no such reading and
    /// are refused.
    fn targets_into(
        &self,
        lhs: &Expression,
        src: &DualRail,
        nba: bool,
        ctx: &ExprCtx,
        out: &mut Vec<(String, String, String)>,
        written: &mut BTreeMap<String, Vec<(usize, usize)>>,
    ) -> Result<(), EncodeError> {
        match lhs {
            Expression::Var(n) => {
                self.writable(n)?;
                let w = self.width_of(n)?;
                if w > 0 {
                    claim(written, n, 0, w - 1)?;
                }
                let fitted = src.fit(w);
                push_write(out, n, fitted.val, fitted.kwn);
            }
            Expression::Select { min, max, value } => {
                if const_index(min).is_none() || const_index(max).is_none() {
                    // A run-time position masks against one variable's whole
                    // word, so it neither flattens nor composes with a sibling.
                    let Expression::Var(n) = &**value else {
                        return Err(EncodeError::Unsupported(
                            "part-select of a non-variable as an assignment target".to_string(),
                        ));
                    };
                    self.writable(n)?;
                    if is_static(min) && is_static(max) {
                        return Err(EncodeError::Unsupported(bad_select_bound(min, max)));
                    }
                    let w = self.width_of(n)?;
                    if w > 0 {
                        claim(written, n, 0, w - 1)?;
                    }
                    out.push(self.dyn_target(n, min, max, src, nba, ctx)?);
                    return Ok(());
                }
                let (n, win) = self.flat_target(lhs)?;
                self.writable(&n)?;
                let w = self.width_of(&n)?;
                // The right-hand side is fitted to the *whole* outermost
                // window, out-of-range bits included, so the bits that do
                // survive keep the positions they were assigned.
                let fitted = src.fit(self.target_width(lhs)?);
                let (bv, bk) = match out.iter().position(|(m, _, _)| *m == n) {
                    Some(i) => (out[i].1.clone(), out[i].2.clone()),
                    None => self.base_rails(&n, nba, ctx),
                };
                let Some(win) = win else {
                    push_write(out, &n, bv, bk);
                    return Ok(());
                };
                claim(written, &n, win.off, win.off + win.top)?;
                let piece = fitted.slice(win.top, 0);
                push_write(
                    out,
                    &n,
                    splice(&bv, w, win.off + win.top, win.off, &piece.val),
                    splice(&bk, w, win.off + win.top, win.off, &piece.kwn),
                );
            }
            Expression::Concat(items) => {
                let total = self.target_width(lhs)?;
                if total == 0 {
                    return Err(EncodeError::Unsupported("empty concatenation".to_string()));
                }
                let fitted = src.fit(total);
                let mut off = total;
                for item in items {
                    let iw = self.target_width(item)?;
                    if iw == 0 {
                        continue;
                    }
                    let piece = fitted.slice(off - 1, off - iw);
                    self.targets_into(item, &piece, nba, ctx, out, written)?;
                    off -= iw;
                }
            }
            _ => {
                return Err(EncodeError::Unsupported(
                    "assignment target is neither a variable, a part-select nor a concatenation"
                        .to_string(),
                ));
            }
        }
        Ok(())
    }

    /// A write through a run-time part-select position. 11.5.1's out-of-range
    /// and x/z-position cases both fall out of masking the same x-padded word
    /// [`lower_dynamic_select`] reads from: the mask is the window shifted to
    /// the biased position, and the padding it spills onto is dropped when the
    /// word is cut back out.
    pub(crate) fn dyn_target(
        &self,
        name: &str,
        min: &Expression,
        max: &Expression,
        src: &DualRail,
        nba: bool,
        ctx: &ExprCtx,
    ) -> Result<(String, String, String), EncodeError> {
        let Some((lo, w)) = dyn_span(min, max) else {
            return Err(EncodeError::Unsupported(
                "part-select assignment target with neither constant bounds nor a \
                 constant width"
                    .to_string(),
            ));
        };
        let n = self.width_of(name)?;
        let g = dyn_geometry(lo, n, w, ctx).map_err(EncodeError::Expr)?;
        let window = format!("0ub{}_{}{}", g.m, "0".repeat(g.m - w), "1".repeat(w));
        let mask = bind_if_long(
            ctx,
            &ite(&g.guard, &format!("({window} << {})", g.amt), &zeros(g.m)),
        );
        let fitted = src.fit(w);
        let (bv, bk) = self.base_rails(name, nba, ctx);
        // `piece` is the incoming word lifted to the padded width and slid to
        // the same position as the mask; only the masked bits are ever read
        // back out, so the bits it shifts in are irrelevant.
        let merged = |base: &str, piece: &str| {
            let lifted = if g.m > w {
                format!("({} :: {piece})", zeros(g.m - w))
            } else {
                paren(piece)
            };
            let body = format!(
                "(({} & (!{mask})) | (({lifted} << {}) & {mask}))",
                g.pad_rail(base),
                g.amt
            );
            if g.pad == 0 {
                body
            } else {
                format!("{body}[{}:{}]", n + g.pad - 1, g.pad)
            }
        };
        Ok((
            name.to_string(),
            merged(&bv, &fitted.val),
            merged(&bk, &fitted.kwn),
        ))
    }

    /// One assignment's writes as `(variable, new whole-word val, new kwn)`,
    /// at most one per variable — [`targets_into`](Self::targets_into) folds a
    /// rail written by several members of a concatenation target into one.
    /// `ctx` is the read context for the right-hand side and, via its
    /// [`RailView`], the write-splice base (see [`base_rails`](Self::base_rails)).
    pub(crate) fn assignment_writes(
        &self,
        lhs: &Expression,
        rhs: &Expression,
        nba: bool,
        ctx: &ExprCtx,
    ) -> Result<Vec<(String, String, String)>, EncodeError> {
        let src = emit_expr(rhs, ctx)?;
        let mut targets = Vec::new();
        self.targets(lhs, &src, nba, ctx, &mut targets)?;
        Ok(targets)
    }

    // Triggering

    /// `σ(v) ≠ σ'(v)` for the mangled name `m` between two of its rail copies,
    /// each named by its suffix prefix (`""` for the state itself, `"new_"`,
    /// `"step_"`): the `$chg` family's comparison, in one place.
    ///
    /// Under [`XzMode::Merged`] the value rails are compared canonically: a
    /// state word's bits under an `x` are junk (a free input's are literally
    /// unconstrained), and junk moving is not a value change. Under
    /// [`XzMode::Split`] those bits *are* the value, so the comparison is the
    /// raw one and `x -> z` becomes an event.
    pub(crate) fn rails_differ(&self, m: &str, a: &str, b: &str) -> String {
        let (av, ak) = (format!("{m}${a}val"), format!("{m}${a}kwn"));
        let (bv, bk) = (format!("{m}${b}val"), format!("{m}${b}kwn"));
        // EXT(xz-split)
        if self.cur.xz.is_split() {
            return format!("(({av} != {bv}) | ({ak} != {bk}))");
        }
        format!("((({av} & {ak}) != ({bv} & {bk})) | ({ak} != {bk}))")
    }

    /// `trigger(ee, σ, σ')` for one event item, read between the current state
    /// and the `$new_*` defines.
    pub(crate) fn trigger(&self, t: &Trig) -> Result<String, EncodeError> {
        // A derived level sensitivity on a bare name is exactly the `{m}$chg`
        // DEFINE; reuse it instead of inlining a second copy.
        if let Trig::Level(name) = t {
            self.width_of(name)?;
            return Ok(format!("{}$chg", mangle(name)));
        }
        let (expr_cur, expr_new) = match t {
            Trig::Item { expr, .. } => (emit_expr(expr, &self.cur)?, emit_expr(expr, &self.new)?),
            Trig::Level(name) => {
                let e = Expression::Var(name.clone());
                (emit_expr(&e, &self.cur)?, emit_expr(&e, &self.new)?)
            }
        };
        let edge = match t {
            Trig::Item { edge, .. } => *edge,
            Trig::Level(_) => &Edge::Level,
        };
        // Comparing both rails is exactly `σ(e) ≠ σ'(e)`, since an `emit_expr`
        // result is canonical under the merge and a code-point-per-value under
        // the split. Either way it agrees with the `{m}$chg` shortcut above.
        if matches!(edge, Edge::Level) {
            return Ok(format!(
                "(({} != {}) | ({} != {}))",
                expr_cur.val, expr_new.val, expr_cur.kwn, expr_new.kwn
            ));
        }
        // Edges look at the least-significant bit only.
        let lsb = |r: &DualRail| {
            (
                format!("{}[0:0]", paren(&r.val)),
                format!("{}[0:0]", paren(&r.kwn)),
            )
        };
        let (ov, ok) = lsb(&expr_cur);
        let (nv, nk) = lsb(&expr_new);
        let one = ones(1);
        let zero = zeros(1);
        let is0 = |v: &str, k: &str| format!("(({k} = {one}) & ({v} = {zero}))");
        let is1 = |v: &str, k: &str| format!("(({k} = {one}) & ({v} = {one}))");
        let isx = |k: &str| format!("({k} = {zero})");
        let pos = format!(
            "(({} & (!{})) | ({} & {}))",
            is0(&ov, &ok),
            is0(&nv, &nk),
            isx(&ok),
            is1(&nv, &nk)
        );
        let neg = format!(
            "(({} & (!{})) | ({} & {}))",
            is1(&ov, &ok),
            is1(&nv, &nk),
            isx(&ok),
            is0(&nv, &nk)
        );
        Ok(match edge {
            Edge::Pos => pos,
            Edge::Neg => neg,
            Edge::Both => format!("({pos} | {neg})"),
            Edge::Level => unreachable!("handled above"),
        })
    }

    pub(crate) fn trigger_any(&self, items: &[Trig]) -> Result<String, EncodeError> {
        let parts = items
            .iter()
            .map(|i| self.trigger(i))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(any_of(&parts))
    }

    // Emission

    pub(crate) fn sched_values(&self) -> Vec<String> {
        let mut v: Vec<String> = (0..self.procs.len())
            .filter(|i| self.procs[*i].bundle.is_none())
            .map(|i| format!("p{i}"))
            .collect();
        // EXT(bundled): one value per set, and none for its members (the
        // `filter` above).
        v.extend((0..self.bundles.len()).map(|b| format!("b{b}")));
        v.push("nba".to_string());
        // EXT(zero-delay)
        v.push("zero_delay".to_string());
        v.push("time".to_string());
        v
    }

    /// The status `step_{l,i}` leaves the process in after executing position
    /// `k`, as an SMV `p$flag` value. Shared by the micro-step path in
    /// [`emit_relation`] and the staged chain, so the two cannot drift.
    ///
    /// The per-position `case` falls back to [`FINISHED`], so a position this
    /// answers `FINISHED` for contributes no arm; the constant is shared with
    /// `rules.rs` precisely so that comparison is by construction and not by
    /// two spellings that happen to agree.
    pub(crate) fn step_flag_at(instr: &Instr) -> &'static str {
        match instr {
            Instr::Branch { .. } => "ready",
            Instr::Wait { .. } => "wait_event",
            Instr::Delay { .. } => "delayed",
            // EXT(finish). The `finished` value itself is not the extension —
            // §Discussion's Initial blocks introduces exactly that status sink
            // for a body that runs off its end, which is the arm below.
            // The halting process's own status. `finishing` puts every other
            // process here too, which is what makes the halt global.
            Instr::Finish => FINISHED,
            // End of an `initial` body is the `finished` sentinel.
            other if other.successor() == 0 => FINISHED,
            _ => "ready",
        }
    }

    /// The `DEFINE` / `INVAR` / `ASSIGN` sections that make up the transition
    /// relation.
    ///
    /// Reads as the paper's rule figure: four rules, `upd_v`, `<_σ`, and then
    /// one line per extension the design or the flags asked for. Every one of
    /// them contributes guarded arms to [`Relation`]; nothing here writes SMV,
    /// and [`Relation::render`] is what turns the slots into sections.
    ///
    /// The extensions run after the rules because three of them read what the
    /// rules put in: `ext::finish` consumes the `( finish )` sites rule Always
    /// and `ext::atomic` gate, `ext::fuse_nba` reads which variables a step can
    /// write, and `ext::zero_delay`'s wake arm has to sit below rule Time's.
    pub(crate) fn emit_relation(&self) -> Result<String, EncodeError> {
        let mut r = Relation::default();
        // Each scope's name is stamped onto every arm the emitter contributes
        // and printed beside it in the model, so the emitted `case` reads back
        // as the rule figure; see [`Relation::in_rule`].
        r.in_rule("rule ContAssign", |r| self.rule_cont_assign(r))?;
        r.in_rule("rule Always", |r| self.rule_always(r))?;
        r.in_rule("rule NBA", |r| self.rule_nba(r));
        r.in_rule("rule Time", |r| self.rule_time(r));
        r.in_rule("upd_v", |r| self.upd(r))?;
        r.in_rule("<_sigma", |r| self.order(r));

        // EXT(zero-delay) is not conditional: the `#0` rule is always in the
        // relation, since the IR can always carry a `#0`.
        r.in_rule("EXT(zero-delay)", |r| ext::zero_delay(self, r));
        if self.has_atomic() {
            r.in_rule("EXT(atomic)", |r| ext::atomic(self, r))?;
        }
        if self.has_bundles() {
            r.in_rule("EXT(bundled)", |r| ext::bundled(self, r));
        }
        if self.comb_ordered() {
            r.in_rule("EXT(comb-start)", |r| ext::comb_start(self, r));
        }
        if self.has_finish() {
            r.in_rule("EXT(finish)", |r| ext::finish(self, r));
        }
        if self.time == TimeRule::JumpToDeadline {
            r.in_rule("EXT(jump-to-deadline)", |r| ext::jump_to_deadline(self, r));
        }
        if self.time == TimeRule::Relative {
            r.in_rule("EXT(relative-time)", |r| ext::relative_time(self, r));
        }
        if self.fuse == Fusion::Quiescent {
            r.in_rule("EXT(fuse)", |r| ext::fuse_nba(self, r));
        }
        Ok(r.render(self))
    }
}

/// The largest value a `w`-bit word can hold. Saturates rather than shifting
/// out: a delay expression wider than the host word is already past any bound
/// worth sizing a clock to.
fn max_value(w: usize) -> usize {
    usize::MAX
        .checked_shr(usize::BITS.saturating_sub(w as u32))
        .unwrap_or(0)
}

/// Where a constant part-select target lands on its variable: right-hand-side
/// position `j` writes bit `j + off`, for `j` in `0..=top`.
/// See [`Model::flat_target`].
struct Window {
    off: usize,
    top: usize,
}

/// Record that `n`'s bits `[lo, hi]` are taken by this assignment target, or
/// refuse if an earlier member of the same target already took one of them.
/// Two values for one bit, and the IR fixes no order between the members.
fn claim(
    written: &mut BTreeMap<String, Vec<(usize, usize)>>,
    n: &str,
    lo: usize,
    hi: usize,
) -> Result<(), EncodeError> {
    let taken = written.entry(n.to_string()).or_default();
    if taken.iter().any(|&(l, h)| lo <= h && l <= hi) {
        return Err(EncodeError::Unsupported(format!(
            "variable `{n}` is written twice over the same bits in one assignment target"
        )));
    }
    taken.push((lo, hi));
    Ok(())
}

/// One whole-word write per rail: a repeat replaces the entry it spliced into,
/// keeping the position of that rail's first write so the list stays in member
/// order.
fn push_write(out: &mut Vec<(String, String, String)>, n: &str, val: String, kwn: String) {
    match out.iter().position(|(m, _, _)| m == n) {
        Some(i) => out[i] = (n.to_string(), val, kwn),
        None => out.push((n.to_string(), val, kwn)),
    }
}
