// A bound the translator cannot evaluate — `n` is written procedurally, so it
// is a state variable, not a constant. There is no trip count to fold, so the
// loop is unrolled *bounded*: `boundedUnrollLimitVS` copies of the body, each
// guarded by the loop's own condition, and a final guard that asserts false.
// Faithful for any execution taking at most that many iterations, and loud
// rather than silently short past it.
// The loop variable is a real variable on this path: it is written by the init
// and step legs and *read* from the state, not folded into a literal the way
// loop_unrolled_distinct.sv pins for a canonical loop.
// assert: ( ls ( := top.i 32'sb0 ) ( if ( <s top.i top.n ) ( ls ( := top.acc ( + top.acc 8'b1 ) ) ( := top.i ( + top.i 32'sb1 ) ) ) )
// assert: ( if ( <s top.i top.n ) ( assert 1'b0 ) ) )
// deny: ( := top.i 32'b1 )
module top;
  reg [7:0] acc;
  integer n;
  integer i;
  initial begin
    acc = 8'd0;
    n = 3;
    for (i = 0; i < n; i = i + 1) acc = acc + 8'd1;
  end
endmodule
