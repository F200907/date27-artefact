// Edge polarity survives into the IR: posedge/negedge/edge each
// become a parenthesized event item carrying the edge, while a level-sensitive
// @(x) stays a bare expr. `trigger` in the queueless transition needs this
// distinction.
// assert: ( event ( ( posedge top.clk ) ( negedge top.rst ) ) ( <= top.q top.d
// assert: ( event ( ( negedge top.rst ) ) ( <= top.r top.d
// assert: ( event ( ( edge top.clk ) ) ( <= top.b top.d
// assert: ( event ( top.a ) ( := top.s top.a
// deny: ( event ( top.clk
module top;
  reg clk, rst, d, q, r, s, a, b;
  always @(posedge clk, negedge rst) q <= d;
  always @(negedge rst) r <= d;
  always @(edge clk) b <= d;
  always @(a) s = a;
  initial begin clk = 1'b0; rst = 1'b0; d = 1'b1; a = 1'b0; end
endmodule
