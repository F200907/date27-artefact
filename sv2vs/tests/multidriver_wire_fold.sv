// Four drivers are one n-ary head, not a nest of pairs: every table in LRM
// 6.6 is associative and commutative, so there is no fold order to pin.
// assert: ( assign top.w ( resolve wire top.w._d0 top.w._d1 top.w._d2 top.w._d3 ) )
module top;
  reg a, b, c, d;
  wire w;
  assign w = a;
  assign w = b;
  assign w = c;
  assign w = d;
  initial begin a = 1'b1; b = 1'b1; c = 1'b1; d = 1'b1; end
endmodule
