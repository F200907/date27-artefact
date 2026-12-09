// A d-dimensional unpacked array scalarizes to the same one-name-
// per-element form a 1-D one does, with one `<idx>` segment per dimension
// (row-major, first index outermost) -- no second separator.
// assert: top.m.0.0[8]
// assert: top.m.1.2[8]
// deny: top.m.2.0
// deny: top.m.0.3
module top;
  reg [7:0] m [0:1][0:2];
  initial begin m[0][0] = 8'd1; m[1][2] = 8'd2; end
endmodule
