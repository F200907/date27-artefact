// A net declaration assignment is a continuous assign (LRM 10.5), so it is an
// ordinary driver and gets renamed like any other -- the shorter spelling of
// multidriver_wire_pair.sv.
// assert: ( block 0 ( assign top.w._d0 top.a ) )
// assert: ( block 1 ( assign top.w._d1 top.b ) )
// assert: ( assign top.w ( resolve wire top.w._d0 top.w._d1 ) )
module top;
  reg a, b;
  wire w = a;
  assign w = b;
  initial begin a = 1'b0; b = 1'b1; end
endmodule
