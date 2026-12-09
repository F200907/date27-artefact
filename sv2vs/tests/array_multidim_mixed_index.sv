// Only the dimensions indexed at runtime are expanded: a constant index is
// folded into the name, so `m[1][j]` chains over j alone rather than over
// the whole product.
// assert: ( if ( == top.j 0 ) ( := top.m.1.0
// assert: ( if ( == top.j 2 ) ( := top.m.1.2
// deny: ( := top.m.0.
module top;
  reg [7:0] m [0:1][0:2];
  reg [1:0] j;
  initial m[1][j] = 8'd7;
endmodule
