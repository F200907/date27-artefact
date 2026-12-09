// A read with every index dynamic nests one guarded tree per dimension: the
// inner one resolves j to a single element, so the outer tree's leaves are
// whole reads rather than names. Depth is the sum of the per-dimension tree
// depths, never the product of the dimensions' sizes.
// assert: ( ? ( && ( >= top.i 1'b0 ) ( <= top.i 1'b1 ) ) ( ? ( select 32'sb0 32'sb0 top.i ) ( ? ( && ( >= top.j 1'b0 )
// assert: ( ? ( select 32'sb0 32'sb0 top.j ) top.m.1.1 top.m.1.0 )
// assert: 8'bxxxxxxxx
// deny: ( ==
module top;
  reg [7:0] m [0:1][0:1];
  reg [7:0] r;
  reg i, j;
  initial r = m[i][j];
endmodule
