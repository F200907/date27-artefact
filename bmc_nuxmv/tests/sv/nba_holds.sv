// Non-blocking (`<=`) path, holding half.
// `clk` must be a module *port* so it lands in `( inputs )` and is free for the
// model checker to toggle; an internal `logic clk` would be `( declared )`,
// undriven, and the design would never see an edge.
// `q` is only ever x or the 1 the flip-flop drives, never 0.
// Twin: nba_violated.sv (same design, assertion negated).
module top(input logic clk);
  logic q;
  always_ff @(posedge clk) begin
    q <= 1'b1;
    assert (q !== 1'b0);
  end
endmodule
