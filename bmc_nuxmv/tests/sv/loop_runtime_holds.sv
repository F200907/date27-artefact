// The bounded unrolling end to end, holding half. Twins:
// loop_runtime_violated.sv (perturbation) and loop_runtime_exhausted.sv (the
// guard that makes the approximation loud).
//
// `n` is a variable, so the bound has no constant trip count and the loop is
// not folded: it becomes `boundedUnrollLimitVS` copies of the body, each
// guarded by `i < n`, and the loop variable is read from the state rather than
// substituted into it. Three iterations fire and thirteen do not, so this is
// also the check that a guard which does *not* fire changes nothing.
module top;
  reg [7:0] n = 8'd3;
  reg [7:0] count;
  reg [7:0] i;
  initial begin
    count = 8'd0;
    for (i = 8'd0; i < n; i = i + 8'd1) count = count + 8'd1;
    assert (count == 8'd3);
  end
endmodule
