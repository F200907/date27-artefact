// flags: --star-is-comb
// Only an *implicit* @* converts. An explicit sensitivity list is not
// what Lööw's modification touches, and a list that happens to name every read
// is indistinguishable from @* once in the IR -- which is why this flag lives
// in sv2vs, where slang still has TimingControlKind::ImplicitEvent, and not in
// the encoder.
// assert: ( block 1 ( always ( event ( top.a ) ( := top.c top.a ) ) ) )
// deny: always_comb
module top;
  logic a, c;
  assign a = 1'b1;
  always @(a) c = a;
endmodule
