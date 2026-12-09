// flags: --star-is-comb
// `always @* S;` lowers as `( always_comb S )` under the flag -- the
// event control is dropped and the encoder synthesises the trailing
// level-wait, which is what gives the block always_comb's execute-at-time-zero
// behaviour (LRM 9.2.2.2.2). Matches Lööw's baseline, which gives `always @(*)`
// always_comb semantics; the standard's reading is the default, see
// star_comb_off_by_default.
// assert: ( block 1 ( always_comb ( := top.c top.a ) ) )
// deny: event
module top;
  logic a, c;
  assign a = 1'b1;
  always @* c = a;
endmodule
