// For-loops are unrolled at translation time and each iteration must fold its
// own loop-variable value. Before 2026-07-20 every iteration emitted the same
// select, so all four assignments were identical.
// assert: ( select 32'sb0 32'sb0 top.m
// assert: ( select 32'sb1 32'sb1 top.m
// assert: ( select 32'sb10 32'sb10 top.m
module top;
  reg [3:0] m;
  integer i;
  initial for (i = 0; i < 3; i = i + 1) m[i] = 1'b1;
endmodule
