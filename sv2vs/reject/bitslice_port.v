// expect: is bound by more than one port entry
// An old-style bit-slice port list gives both port entries the same internal
// symbol, so a read of `arg` in the body would resolve to one arbitrary slice
// -- portResolutionVS is keyed by that symbol and takes the first match. The
// ambiguity is caught once per instance, in handle(InstanceSymbol),
// which is the only place it is caught at all.
// bitslice_port_hierarchical.v is the same defect reached the other way.
module test(arg[15:8], arg[7:0]);
  input [15:0] arg;
  reg [15:0] seen;
  always @(arg) seen = arg;
endmodule

module top;
  reg [7:0] hi, lo;
  test dut(hi, lo);
endmodule
