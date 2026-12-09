// Multi-cycle clocked design (`always_ff` + `<=`), violated half.
// The asserted state is four posedges deep: `sr` walks 1 -> 2 -> 4 -> 8, one
// left shift per edge, and only the fourth commit makes `sr === 4'd8` readable
// by the assert on the edge after that. This is the fixture that makes the
// bounded proof a claim about a *sequence* rather than a single transition.
// `clk` is a module port so it is a free input the checker may toggle; see
// nba_holds.sv for why an internal `logic clk` would never produce an edge.
// Twin: shiftreg_holds.sv (same design, `4'd8` -> `4'd9`).
module top(input logic clk);
  logic [3:0] sr;
  initial sr = 4'b0001;
  always_ff @(posedge clk) begin
    sr <= sr << 1;
    assert (sr !== 4'd8);
  end
endmodule
