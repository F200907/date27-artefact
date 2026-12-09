// flags: --loops
// A native loop re-evaluates its guard every iteration, so a user call in one
// cannot be hoisted the way `visitConditional` hoists an `if`'s: the
// expansion is emitted *before* the statement, which for a loop guard would
// run it once instead of per iteration. Refused rather than silently emitted
// at the wrong place.
// expect: user function call in a loop guard
module top;
  reg [3:0] i;
  function [3:0] bump(input [3:0] a);
    bump = a + 4'd1;
  endfunction
  initial begin
    i = 4'd0;
    while (bump(i) < 4'd3) i = i + 4'd1;
  end
endmodule
