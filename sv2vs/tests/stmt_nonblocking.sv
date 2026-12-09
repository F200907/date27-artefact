// Non-blocking assignments emit <=, blocking emit := -- in one block they are
// rejected (reject/mixed_assign.v), so here they are in separate blocks.
// assert: ( <= top.q top.d
// assert: ( := top.r
module top;
  reg clk, d, q, r;
  always @(posedge clk) q <= d;
  always @(d) r = d;
  initial begin clk = 1'b0; d = 1'b1; end
endmodule
