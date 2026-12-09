// Every driver ghost is declared, at the *net's* full width -- it holds one
// driver's whole contribution, so it is as wide as the net it resolves into.
// assert: ( declared top.a[4] top.b[4] top.w[4] top.w._d0[4] top.w._d1[4] )
module top;
  reg [3:0] a, b;
  wire [3:0] w;
  assign w = a;
  assign w = b;
  initial begin a = 4'b0011; b = 4'b0011; end
endmodule
