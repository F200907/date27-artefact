// A port reference resolves to the connection expression
// in the scope it was WRITTEN in, so leaf's `x` is top's `s`, not top.u0.x.
// assert: := top.z top.s
// deny: top.u0.x
module leaf(input wire x, output reg z);
  always @(x) z = x;
endmodule
module top;
  reg s; reg z;
  leaf u0(.x(s), .z(z));
  initial s = 1'b1;
endmodule
