// A deliberately DEAD design: `!a` holds, but only because nothing ever runs.
//
// `stuck` is declared and never driven, so it stays x for the whole run and no
// posedge is ever detected on it. The process therefore parks in `wait_event`
// at position 1 and never leaves — exactly the shape of the historical encoder
// bug (wake predicate keyed on the wrong program counter), where every
// acceptance test passed against a completely inert transition relation.
//
// The body is written so that *running it even once* would raise `a`:
// `q = 1'b1` immediately precedes `assert (q === 1'b0)`. So `HOLDS` here is
// proof that the process is parked, and the progress diagnostic must
// report `assert reached=no`. It has no holds/violated twin — it is the
// vacuous case itself, not a design under test.
module top (input logic clk);
  logic stuck;
  logic q;

  always @(posedge stuck) begin
    q = 1'b1;
    assert (q === 1'b0);
  end
endmodule
