// The portmap must survive visiting a child instance: `probe = a` is written
// after the leaf instantiation and must still resolve through top's portmap.
// This is the exact disconnect the portmap *stack* was introduced to fix.
// assert: := top.m.probe top.s
module leaf(input wire x); endmodule
module mid(input wire a);
  leaf l(.x(a));
  reg probe;
  always @(a) probe = a;
endmodule
module top;
  reg s;
  mid m(.a(s));
  initial s = 1'b1;
endmodule
