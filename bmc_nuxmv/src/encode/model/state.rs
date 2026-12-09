//! `σ` and `σ₀`: the `VAR` block that declares the state, and the `INIT`
//! constraint that pins its initial value.
//!
//! `σ = (x, y, s, t, a)` becomes, per declared or input name `v`:
//!
//! | SMV | `σ` |
//! |---|---|
//! | `v$val`, `v$kwn` | `x(v)`, dual-rail (`EXT(words)`) |
//! | `v$nba_val`, `v$nba_kwn`, `v$nba_pending` | `y(v)`, single-slot, last-write-wins |
//! | `v$prev_val`, `v$prev_kwn` | neither — a snapshot kept for readable traces |
//! | `v$drv_val`, `v$drv_kwn` | neither — a free input's unconstrained driver |
//!
//! and per process `p{i}`: `p{i}$flag` (`s(p)`'s status), `p{i}$pc` and
//! `p{i}$deadline` (the two parameters a status carries). Then the globals `t`,
//! `a`, the witness `seen`, and `sched`, the scheduler-choice indicator.
//!
//! `σ₀` adds two things beyond the paper's: `prev_* = *`, so no spurious edge is
//! visible out of the initial state, and — since an `always_comb`'s derived
//! event control sits at the *end* of its body — every process starts ready at
//! pc 1, which runs a comb body once at time 0 where an `always_ff` parks on its
//! event control first.

use super::super::*;

impl Model<'_> {
    pub(crate) fn emit_var(&self) -> String {
        let mut out = String::new();
        emit!(out, "MODULE main");
        emit!(out, "VAR");
        for (name, w) in &self.vars {
            emit_variable_decls(&mut out, name, *w);
        }
        for (i, p) in self.procs.iter().enumerate() {
            let kind = match p.kind {
                ProcKind::ContAssign => "cont_assign",
                ProcKind::Always => "procedural",
                ProcKind::Comb => "always_comb",
                ProcKind::Initial => "initial",
            };
            let bundle = match p.bundle {
                // EXT(bundled)
                Some(b) => format!(", fired by bundled set b{b}"),
                None => String::new(),
            };
            emit!(out, "  -- process {i} ({kind}{bundle})");
            emit!(
                out,
                "  p{i}$flag : {{ready, wait_update, wait_event, delayed, finished}};"
            );
            // The flattened body gives a finite pc domain.
            emit!(out, "  p{i}$pc : 1..{};", p.pc_bound());
            // Absolute wake time `t + d`, so the word must hold the largest
            // deadline reachable under the time bound — or, under
            // EXT(relative-time), a countdown, whose largest value is one
            // `#d`. See [`time_width`].
            emit!(
                out,
                "  p{i}$deadline : unsigned word[{}];",
                self.time_width()
            );
        }
        // One unconstrained ghost input per `$random` call site: never
        // assigned, so the model checker picks it freely each step. `$random`
        // is known, so only the value word is declared; `emit_expr` supplies
        // an all-ones `kwn` rail.
        for site in random_sites(self.design) {
            emit!(
                out,
                "  {} : unsigned word[{RANDOM_WIDTH}]; -- $random ghost input",
                random_input_name(site)
            );
        }
        // A free input's next value is an unconstrained VAR rather than an
        // unassigned `v$val`, because `v$new_val` (which the trigger predicate
        // reads) must be a DEFINE over the current state.
        if !self.free.is_empty() {
            emit!(out, "  -- free inputs: unconstrained every step");
        }
        for (name, w) in &self.vars {
            if self.free.contains(name) {
                let m = mangle(name);
                emit!(out, "  {m}$drv_val : unsigned word[{w}];");
                emit!(out, "  {m}$drv_kwn : unsigned word[{w}];");
            }
        }
        emit!(out, "  -- global");
        emit!(
            out,
            "  sched : {{{}}}; -- scheduler choice (the indicator `i`)",
            self.sched_values().join(", ")
        );
        if self.time.has_absolute_clock() {
            // Bounded by `t$new`'s guard at `time_bound`, not by the type; see
            // [`time_width`].
            emit!(
                out,
                "  t : unsigned word[{}]; -- simulation time (<= {})",
                self.time_width(),
                self.time_bound
            );
        } else {
            // EXT(relative-time): no clock, so no horizon. The one thing `t`
            // was read for outside the scheduler is the progress probe, and a
            // monotone bit answers that question without a magnitude.
            emit!(
                out,
                "  t$moved : boolean; -- rule Time has advanced the clock at least once"
            );
        }
        // Failed-assertion accumulator `a` (see [`emit_invarspec`]): monotone,
        // must remember a past violation, so it is a `boolean` VAR.
        emit!(out, "  a : boolean; -- failed-assertion accumulator");
        // Progress/vacuity witness `seen`: same shape as `a` (monotone, init
        // FALSE, raised by the same per-assert sites) but without the
        // condition guard, so it records that an assert was evaluated. Pure
        // instrumentation, read only by [`Probe::AssertReached`].
        emit!(out, "  seen : boolean; -- assertion-evaluated witness");
        // EXT(comb-start): declared only when the constraint is live, so the
        // default model carries no `$started` ghost at all.
        // One monotone witness per procedure an `always_comb` must wait for.
        // Exact where `pc = 1 & flag = ready` is not; see [`CombStart`].
        for i in self.startup_procs() {
            emit!(
                out,
                "  p{i}$started : boolean; -- process {i} has been scheduled"
            );
        }
        out
    }

    /// Width of the word carrying `t` and every `p$deadline`.
    ///
    /// Both are one type, because rule Time compares them (`p$deadline = t`)
    /// and rule Delay builds one from the other (`t + d`), and nuXmv's word
    /// operators are width-homogeneous. Sized to the largest value either can
    /// hold, so neither ever wraps: `t` clamps at `time_bound` because `t$new`
    /// guards the increment, not because the type ran out.
    ///
    /// A word, not the `0..N` range that would carry the same values: nuXmv
    /// expands a range's magnitude rather than its bit width.
    ///
    /// EXT(relative-time): with no `t` the only value is a countdown, which is
    /// only ever *set* to a literal `d ≤ max_delay` and only ever *decreases*.
    /// So the domain is exact, and the no-wrap obligation is discharged by
    /// those two facts rather than by a saturating guard.
    pub(crate) fn time_width(&self) -> usize {
        if self.time.has_absolute_clock() {
            time_word_width(self.time_bound + self.max_delay)
        } else {
            time_word_width(self.max_delay)
        }
    }

    /// A literal of [`time_width`](Self::time_width), for the `t`/`p$deadline`
    /// word to be compared or added against.
    pub(crate) fn time_const(&self, v: usize) -> String {
        format!("0ud{}_{v}", self.time_width())
    }

    /// What rule Delay parks a process on for `#d`: an absolute wake time
    /// `t + d`, or — EXT(relative-time) — the countdown `d` itself.
    ///
    /// Every site that writes a deadline goes through this, so the two
    /// encodings cannot drift: rule Delay, and EXT(atomic)'s copy of it.
    pub(crate) fn deadline_at(&self, ticks: usize) -> String {
        if self.time.has_absolute_clock() {
            format!("t + {}", self.time_const(ticks))
        } else {
            self.time_const(ticks)
        }
    }

    /// The deadline one `Instr::Delay` writes, constant amount or not.
    ///
    /// A computed `#d` (§9.4.1) is countdown-only: `t + d` needs `time_bound`
    /// to size `t` and to guard rule Time, and a run-time amount gives nothing
    /// to compute that from, so the absolute clock refuses rather than encode
    /// against a horizon it can overrun.
    ///
    /// §9.4.1 again for the x/z reading — an amount that "evaluates to an
    /// unknown or high-impedance value shall be interpreted as zero delay".
    /// That is per value, not per bit, so the whole word is gated on `kwn`
    /// being all ones rather than handed over masked.
    pub(crate) fn delay_deadline(
        &self,
        ticks: Option<usize>,
        time: &Expression,
    ) -> Result<String, EncodeError> {
        let Some(ticks) = ticks else {
            if self.time.has_absolute_clock() {
                return Err(EncodeError::Unsupported(
                    "non-constant delay amount under an absolute clock \
                     (`--relative` carries deadlines as countdowns and can hold one)"
                        .to_string(),
                ));
            }
            let w = self.time_width();
            let d = emit_expr(time, &self.cur)?.fit(w);
            return Ok(format!(
                "(case {} = {} : {}; TRUE : {}; esac)",
                d.kwn,
                ones(w),
                d.val,
                self.time_const(0)
            ));
        };
        Ok(self.deadline_at(ticks))
    }

    /// Whether the deadline expression `dl` is due at the *current* instant —
    /// `dl = t` absolutely, `dl = 0` as a countdown.
    ///
    /// Read by the 0-delay rule and by EXT(fuse)'s one-step-later copy of it.
    /// Rule Time's premise `!zero_delay_due` is what keeps a delayed process
    /// off 0 whenever rule Time fires, which is the whole of the `delta >= 1`
    /// argument in [`rule_time`](Model::rule_time).
    pub(crate) fn deadline_due_now(&self, dl: &str) -> String {
        if self.time.has_absolute_clock() {
            format!("{dl} = t")
        } else {
            format!("{dl} = {}", self.time_const(0))
        }
    }

    /// The processes that can ever be `delayed`: exactly those with an
    /// `Instr::Delay` in the flattened body.
    ///
    /// Everything else contributes live word arithmetic over a `p$deadline`
    /// pinned at 0 that nuXmv does not fold away — measured at a 280 s timeout
    /// against a 1 s hold on `memassign.v`, so this filter is load-bearing
    /// rather than tidiness.
    pub(crate) fn parkable(&self) -> Vec<usize> {
        (0..self.procs.len())
            .filter(|&i| {
                self.procs[i]
                    .body
                    .iter()
                    .any(|instr| matches!(instr, Instr::Delay { .. }))
            })
            .collect()
    }

    pub(crate) fn emit_init(&self) -> String {
        let mut cs: Vec<String> = vec![
            if self.time.has_absolute_clock() {
                format!("t = {}", self.time_const(0))
            } else {
                // EXT(relative-time)
                "t$moved = FALSE".to_string()
            },
            "a = FALSE".to_string(),
            "seen = FALSE".to_string(),
        ];
        // `( init v e )` pins `σ0(v)`; everything else starts all-x.
        let pinned: BTreeMap<&str, &Value> = self
            .design
            .inits
            .iter()
            .map(|i| (base_name(&i.variable), &i.value))
            .collect();
        for (name, w) in &self.vars {
            let m = mangle(name);
            cs.push(format!("{m}$nba_pending = FALSE"));
            // No edge is visible out of the initial state.
            cs.push(format!("{m}$prev_val = {m}$val"));
            cs.push(format!("{m}$prev_kwn = {m}$kwn"));
            if self.free.contains(name) {
                // The environment is free initially too.
                continue;
            }
            match pinned.get(name.as_str()) {
                Some(v) => {
                    // A pinned initialiser is a literal, so `1'bz` reaches
                    // `σ0` as a `z` under the split and as an `x` under the
                    // merge, exactly as it would in an expression.
                    let r = lower_value(v, self.cur.xz).into_rail().fit(*w);
                    cs.push(format!("{m}$val = {}", r.val));
                    cs.push(format!("{m}$kwn = {}", r.kwn));
                }
                None => {
                    cs.push(format!("{m}$val = {}", zeros(*w)));
                    cs.push(format!("{m}$kwn = {}", zeros(*w)));
                }
            }
        }
        for (i, p) in self.procs.iter().enumerate() {
            // σ0: every process ready, always/initial at position 1.
            cs.push(format!("p{i}$flag = ready"));
            cs.push(format!("p{i}$pc = 1"));
            cs.push(format!("p{i}$deadline = {}", self.time_const(0)));
            let _ = p;
        }
        // EXT(comb-start)
        // Nothing has been scheduled in σ0, by definition.
        for i in self.startup_procs() {
            cs.push(format!("p{i}$started = FALSE"));
        }
        format!("INIT\n  {};\n", cs.join(" &\n  "))
    }
}
