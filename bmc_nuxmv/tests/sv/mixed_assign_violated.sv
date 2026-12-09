// Mixed blocking/non-blocking in one block, violated half.
// The point of the pair: `a = 4'd5` is blocking, so it lands *before* the next
// statement evaluates, and the NBA's right-hand side therefore reads the new
// `a` and queues 6 into `b`. Under the paper's formal `S`, which is NBA-only,
// this design has no meaning at all; the tool goes beyond it under the
// relaxed subset, and this is the honest place to show that. A model that read the stale `a` would queue
// x + 1 and never reach 6.
// Two posedges deep, like nba_violated.sv: the first edge only queues the NBA,
// so `b` is still x when that body's assert runs.
// Twin: mixed_assign_holds.sv (same design, `4'd6` -> `4'd7`).
module top(input logic clk);
  logic [3:0] a, b;
  always @(posedge clk) begin
    a = 4'd5;
    b <= a + 4'd1;
    assert (b !== 4'd6);
  end
endmodule
