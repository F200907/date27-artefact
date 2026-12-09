// 1-D unpacked arrays are scalarized to name.<idx>, and the trailer
// must declare every element under exactly that name.
// assert: top.m.0
// assert: top.m.2
// deny: top.m.3
module top;
  reg [7:0] m [0:2];
  initial begin m[0] = 8'd1; m[2] = 8'd3; end
endmodule
