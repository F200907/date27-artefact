// A hierarchical reference must mangle to the same flat name the declaration
// side produced (hierarchicalName walks parentInstance, skipping generates).
// assert: top.m.probe
module mid; reg probe; initial probe = 1'b1; endmodule
module top;
  reg hit;
  mid m();
  initial if (m.probe == 1'b1) hit = 1'b1;
endmodule
