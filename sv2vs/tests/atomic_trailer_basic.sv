// flags: --simulator-order
// #32 S6: the ( atomic <label> 1 .. n ) trailer exists at all, and covers
// 1 .. n for a plain always_ff block. Also pins the companion rule that a
// plain continuous assign gets NO atomic set (the encoder refuses one on a
// ContAssign): block 0 here is `assign`, block 1 is `always_ff`, so the
// deny checks label 0 never appears in an atomic line.
// assert: ( atomic 1 1 2 )
// deny: ( atomic 0
module top;
  reg clk, d, q;
  wire w;
  assign w = d;
  always_ff @(posedge clk) q <= d;
endmodule
