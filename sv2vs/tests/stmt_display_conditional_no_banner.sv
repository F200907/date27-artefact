// A conditional $display argument is only refused when a branch is itself a
// PASS/FAIL banner literal -- an ordinary ternary picking between two
// non-banner strings has nothing the IR can't represent and must keep
// translating.
// assert: ( noop )
module top;
  reg c;
  initial begin
    c = 1'b0;
    $display("%s", c ? "left" : "right");
  end
endmodule
