// Instance-array elements are scalarized <array>.<source-index>, and slang
// slices the wide port connection per element.
// assert: top.m.0.
// assert: top.m.1.
// deny: top.m.2.
module leaf(input wire x); reg r; initial r = x; endmodule
module top;
  reg [1:0] s;
  leaf m[1:0] (.x(s));
  initial s = 2'b10;
endmodule
