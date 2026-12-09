// expect: intra-assignment timing control
// Same for the non-blocking form: `a <= #3 b` would emit `( <= a b )`.
module top;
  reg a, b, c;
  always @(c) a <= #3 b;
endmodule
