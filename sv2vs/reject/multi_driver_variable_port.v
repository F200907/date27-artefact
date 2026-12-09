// expect: driven by more than one block
// A variable output port and a continuous assign both drive w. The port
// connection is still the driver for an internal *variable*, so this
// stays a conflict -- and an unresolvable one, since a procedurally written
// variable has no ghost to rename it to.
module drv(output reg o);
  initial o = 1'b0;
endmodule
module top;
  wire w;
  reg a;
  drv d1(.o(w));
  assign w = a;
  initial a = 1'b1;
endmodule
