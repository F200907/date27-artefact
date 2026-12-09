// expect: intra-assignment timing control
// Event control inside an assignment is the same hole as the delay form:
// `a = @(posedge clk) b` would emit `( := a b )`.
module top;
  reg a, b, c, clk;
  always @(c) a = @(posedge clk) b;
endmodule
