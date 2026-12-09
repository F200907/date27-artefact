// flags: --simulator-order
// #32 S6: an always_comb block's atomic set carries a +1 over its body count,
// for the encoder's synthesised trailing Wait (Model::flatten). Body is a
// single `:=` (count 1), so n = 1 + 1 = 2. This is the one place the two
// flattenings (sv2vs here, bmc_nuxmv's Flattener::place) could silently
// disagree, since the +1 has no statement of its own in the IR.
// assert: ( atomic 0 1 2 )
module top;
  reg d, q;
  always_comb q = d;
endmodule
