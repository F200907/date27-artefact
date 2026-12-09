// The half of the bounded unrolling that keeps it honest. This loop wants 20
// iterations and gets `boundedUnrollLimitVS` = 16 guarded copies, so the
// unrolling is *not* the source's loop — and the design must not be allowed to
// hold anyway with `count` stuck at 16.
//
// The trailing `( if <bound> ( assert 1'b0 ) )` fires exactly when the loop
// would have run once more, so the verdict is `VIOLATED` rather than a quiet
// wrong answer. That is the whole content of this fixture: the approximation
// announces itself. What it cannot do is *say* that is why — an IR `assert`
// carries no reason, so this counterexample and the design's own failing
// assertion look alike (`sv2vs/docs/unsupported.md`, first section).
module top;
  reg [7:0] n = 8'd20;
  reg [7:0] count;
  reg [7:0] i;
  initial begin
    count = 8'd0;
    for (i = 8'd0; i < n; i = i + 8'd1) count = count + 8'd1;
    assert (count == 8'd20);
  end
endmodule
