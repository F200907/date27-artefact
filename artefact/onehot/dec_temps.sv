// dec_temps.sv -- the paper's running example (Fig. "Design of a 4-value
// one-hot encoder"), transcribed whole: both blocks, so this file alone is the
// case study's design and nothing is spliced into it.
//
// Differences from the printed listing, both cosmetic: literals are written
// `1'b0`/`1'b1` rather than `0`/`1`, and the `qd` default lane's conjunction is
// parenthesised. Statement count, statement order, declaration order,
// initialisers and both sensitivity lists are the figure's.
//
// This file is the *source of record* only. What the three runs consume are
// the checked-in `dec_temps.{preemptive,sample,cooperative}.vs`; run.sh
// re-derives the two extremes from here and diffs them, so the IR cannot drift
// from the design it claims to be.
//
// The decode goes through a *stage* of temporaries:
//
//     ta,tb,tc <= decode of (s1,s0)      three separate reads of the select
//     qa..qd   <= f(ta,tb,tc)            reads registers only
//
// so the two halves of the body have different exposure to the environment.
// The select is asynchronous and read three times, so statements 1-3 can
// disagree about it; statements 4-7 read `ta,tb,tc`, which are registers and
// cannot move mid-body (NBA commits are eligible only at quiescence --
// `sched = nba -> !any_ready`, the paper's (NBA) premise). That asymmetry is
// what makes *one* atomic set over statements 1-3 sufficient. Drop the stage --
// decode straight into the four lane registers, so every statement reads the
// select -- and no partition repairs it: only the whole body as one transition
// proves the property, and then for the wrong reason.
//
// GRAMMAR. In the paper's `top` grammar as printed: one flat module of `decl`s
// and two `block`s, statements drawn from `@(ee) S`, `v <= e`, `assert(e)` and
// `S; S`, all scalar. `===` and the two constants are the same two documented
// gaps as the other DUTs -- see README.md, "Grammar conformance". `===` is what
// makes the decode total: the selects are free inputs, unconstrained in every
// transition, so each may be x, and a decoder built from `&&`/`!`
// alone would emit x lanes and fail its own property in every grain, on an
// artifact rather than on the race.
module top (
    input logic clk,
    input logic s1,
    input logic s0
);
  logic qa = 1'b1;
  logic qb = 1'b0;
  logic qc = 1'b0;
  logic qd = 1'b0;
  logic ta = 1'b1;
  logic tb = 1'b0;
  logic tc = 1'b0;

  // Block label 0. IR positions: 1 is the event control, 2-4 the sampling
  // stage, 5-8 the register stage. The middle scenario grants `( atomic 0 2 3
  // 4 )` and nothing else.
  always @(posedge clk) begin
    ta <= (s1 === 1'b0) && (s0 === 1'b0);
    tb <= (s1 === 1'b0) && (s0 === 1'b1);
    tc <= (s1 === 1'b1) && (s0 === 1'b0);
    qa <= ta;
    qb <= tb;
    qc <= tc;
    qd <= (!ta && !tb && !tc);
  end

  // Block label 1: the property. Exactly one lane register is high.
  always @(qa or qb or qc or qd)
    assert (( qa && !qb && !qc && !qd)
         || (!qa &&  qb && !qc && !qd)
         || (!qa && !qb &&  qc && !qd)
         || (!qa && !qb && !qc &&  qd));

endmodule
