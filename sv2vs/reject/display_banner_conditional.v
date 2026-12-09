// expect: $display banner chosen by a conditional expression
// The verdict here is a *value* selected by `c`, not a branch taken by it,
// so there is no faithful ( assert 0 ) to lower it to -- and emitting
// ( noop ) would make the file silently unfalsifiable, the same failure
// mode a mismatched-case banner has before this refusal existed.
module top;
  reg c;
  initial begin
    c = 1'b1;
    $display("%s", c ? "PASSED" : "FAIL");
  end
endmodule
