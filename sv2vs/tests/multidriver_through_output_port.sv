// An instance's output port is a net, so its drivers are the continuous
// assigns inside the instance -- each one registered against the connected
// signal, at a site with a renameable target. A port connection is not
// itself the driver, and counting it as one is what used to refuse this.
// assert: ( block 0 ( assign top.w._d0 top.d1.r ) )
// assert: ( block 2 ( assign top.w._d1 top.a ) )
// assert: ( block 4 ( assign top.w ( resolve wire top.w._d0 top.w._d1 ) ) )
module drv(o);
  output o;
  reg r;
  assign o = r;
  initial r = 1'b0;
endmodule
module top;
  wire w;
  reg a;
  drv d1(.o(w));
  assign w = a;
  initial a = 1'b1;
endmodule
