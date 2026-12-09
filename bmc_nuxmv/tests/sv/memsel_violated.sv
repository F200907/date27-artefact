// Run-time index into a *scalarized* memory, violated half. Falsifying
// it needs the guarded write and the read's mux tree to land on the same
// entry, which is the whole content of the lowering: a tree branching on the
// wrong bit, or leaves in the wrong order, would leave `q` at x forever and
// this would hold vacuously.
// Deeper than its packed cousin `dynsel_violated.sv` — the write is four
// guarded assignments rather than one select, and each costs a micro-step.
// Twin: memsel_holds.sv (same design, assertion negated).
module top(input logic clk, input logic [1:0] addr);
  logic [3:0] mem [0:3];
  logic [3:0] q;
  always @(posedge clk) begin
    mem[addr] <= 4'd6;
    q <= mem[addr];
    assert (q !== 4'd6);
  end
endmodule
