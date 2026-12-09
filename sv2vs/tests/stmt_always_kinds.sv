// The block kind is the *declared* procedure kind, never inferred
// from the assignment operators inside. A source that writes `always` where it
// could have written `always_ff` said so on purpose, and the kind is what the
// BMC reads to pick its initial state -- so `always` must survive as `always`.
// assert: ( always ( event ( top.clk ) ( <= top.q top.d
// assert: ( always_ff ( event ( ( posedge top.clk ) ) ( <= top.r top.d
// assert: ( always_comb ( := top.s top.d
// deny: ( always_ff ( event ( top.clk
module top;
  reg clk, d, q, r, s;
  always @(clk) q <= d;
  always_ff @(posedge clk) r <= d;
  always_comb s = d;
  initial begin clk = 1'b0; d = 1'b1; end
endmodule
