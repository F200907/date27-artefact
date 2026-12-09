// The index of a dynamic read is an index into the *declared* range, so the
// tree branches on the bits of `index - lower` and the guard compares against
// the declared ends. Here lower is 2: `m.2` is the tree's slot 0, and an
// index below 2 is out of range and reads x rather than wrapping into the
// array.
// assert: ( ? ( && ( >= top.i 4'b10 ) ( <= top.i 4'b101 ) )
// assert: ( ? ( select 32'sb0 32'sb0 ( - top.i 4'b10 ) ) top.m.3 top.m.2 )
module top;
  reg [7:0] m [2:5];
  reg [7:0] y;
  reg [3:0] i;
  initial begin i = 4'd3; y = m[i]; end
endmodule
