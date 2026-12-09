// `$random`, holding half. `r` reads a per-call-site free
// ghost input whose `kwn` rail is all-ones, so it is never x -- comparing the
// read against itself always holds, whatever nuXmv picks for `rnd_<site>`.
// Twin: random_violated.sv (same design, asserts a fixed value instead of
// self-equality -- if `$random` ever regressed to a constant, that twin
// would wrongly HOLD instead of failing).
module top;
  logic [31:0] r;
  initial begin
    r = $random;
    assert (r === r);
  end
endmodule
