// `$random`, violated half. Twin: random_holds.sv. Asserting
// a fixed value against a free input fails as soon as nuXmv picks any other
// value for the ghost input `rnd_<site>` -- exactly the nondeterminism
// `$random` lowers into. A mistranslation that pinned `$random` to a
// constant (e.g. always 0) would make this wrongly HOLD instead.
module top;
  logic [31:0] r;
  initial begin
    r = $random;
    assert (r === 32'd0);
  end
endmodule
