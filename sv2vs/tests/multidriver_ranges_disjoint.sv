// Disjoint constant ranges were never a conflict and still are not: one
// driver per group means no resolution, no ghost, and the assigns keep the
// net's own name. Resolution must not fire just because a net is written
// twice.
// assert: ( block 0 ( assign ( select 32'sb1 32'sb0 top.w ) top.a ) )
// assert: ( block 1 ( assign ( select 32'sb11 32'sb10 top.w ) top.b ) )
// deny: top.w._d0
module top;
  reg [1:0] a, b;
  wire [3:0] w;
  assign w[1:0] = a;
  assign w[3:2] = b;
  initial begin a = 2'b01; b = 2'b10; end
endmodule
