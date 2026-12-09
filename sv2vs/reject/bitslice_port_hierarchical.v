// expect: is bound by more than one port entry
// The pr3197917.v shape: an old-style bit-slice port list read through a
// *hierarchical* reference. #23 caught this per reference, inside the static
// walker; that throw went when the two resolution paths became one, so
// this file pins that the rejection survives on the per-instance check
// alone -- including when the reference is written before the instance, as it
// is here, which is what makes that message the one that fires.
module top;
  reg [23:0] hi;
  reg [23:0] lo;
  reg [47:0] seen;
  initial seen = dut.arg;
  test dut(hi, lo);
endmodule

module test(arg[47:24], arg[23:0]);
  input [47:0] arg;
endmodule
