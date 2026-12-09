// #32 S6: without --simulator-order (no // flags: directive here), no
// ( atomic ... ) line is emitted at all -- atomic_sets is populated
// unconditionally inside sv2vs, but the flag gates emission, so the no-flag
// output stays byte-identical to before the flag existed.
// deny: ( atomic
module top;
  reg clk, d, q;
  always_ff @(posedge clk) q <= d;
endmodule
