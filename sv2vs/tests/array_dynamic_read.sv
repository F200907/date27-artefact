// A non-constant index reads as a mux tree on the *bits* of the index, under
// one range guard -- `ceil(log2 n)` deep whatever the array's size. The
// ?-chain this replaced said the same thing at one nesting level per element,
// which no consumer could walk for a real memory. The guard is what
// carries both x rules: out of range, and any x bit in the index.
// assert: ( ? ( && ( >= top.i 1'b0 ) ( <= top.i 1'b1 ) )
// assert: ( ? ( select 32'sb0 32'sb0 top.i ) top.m.1 top.m.0 )
// assert: 8'bxxxxxxxx
// deny: ( ==
module top;
  reg [7:0] m [0:1];
  reg [7:0] y;
  reg i;
  initial begin i = 1'b1; y = m[i]; end
endmodule
