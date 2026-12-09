// flags: --simulator-order --star-is-comb
// #101 with #32 S6: a converted block is counted like a written always_comb --
// body positions plus one for the encoder's synthesised trailing Wait. Body is
// a single `:=` (count 1), so n = 1 + 1 = 2. Counting it as a plain `always`
// would emit a short ( atomic ) and let the run stop before the wait.
// assert: ( atomic 1 1 2 )
module top;
  logic a, c;
  assign a = 1'b1;
  always @* c = a;
endmodule
