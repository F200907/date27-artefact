// Without --star-is-comb, `always @*` keeps the standard's event-control
// lowering (LRM 9.2.2.2.2: always @* "waits until a change occurs", unlike
// always_comb). The flag is an experiment knob, not a correction, so plain
// output must not move.
// assert: ( block 1 ( always ( event ( top.a ) ( := top.c top.a ) ) ) )
// deny: always_comb
module top;
  logic a, c;
  assign a = 1'b1;
  always @* c = a;
endmodule
