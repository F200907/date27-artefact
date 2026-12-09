// Resolution is per conflict group, and a group is the set of drivers writing
// the *same* range: `w[1:0]` twice and `w[3:2]` twice is two independent
// resolutions on one net, not one. The ghosts stay full-width (the rename is
// a rename, never a reshape), so every driver term carries the group's select
// -- spelled in positions, exactly as emitPosition spells one.
// assert: ( block 0 ( assign ( select 32'sb1 32'sb0 top.w._d0 ) top.v1 ) )
// assert: ( block 1 ( assign ( select 32'sb1 32'sb0 top.w._d1 ) top.v2 ) )
// assert: ( block 2 ( assign ( select 32'sb11 32'sb10 top.w._d2 ) top.v3 ) )
// assert: ( block 3 ( assign ( select 32'sb11 32'sb10 top.w._d3 ) top.v4 ) )
// assert: ( block 5 ( assign ( select 32'sb1 32'sb0 top.w ) ( resolve wire ( select 32'sb1 32'sb0 top.w._d0 ) ( select 32'sb1 32'sb0 top.w._d1 ) ) ) )
// assert: ( block 6 ( assign ( select 32'sb11 32'sb10 top.w ) ( resolve wire ( select 32'sb11 32'sb10 top.w._d2 ) ( select 32'sb11 32'sb10 top.w._d3 ) ) ) )
// assert: top.w._d0[4] top.w._d1[4] top.w._d2[4] top.w._d3[4]
module top;
  reg [1:0] v1, v2, v3, v4;
  wire [3:0] w;
  assign w[1:0] = v1;
  assign w[1:0] = v2;
  assign w[3:2] = v3;
  assign w[3:2] = v4;
  initial begin v1 = 2'b00; v2 = 2'b10; v3 = 2'b11; v4 = 2'b10; end
endmodule
