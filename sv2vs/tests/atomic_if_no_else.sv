// flags: --simulator-order
// #32 S6: an else-less `if` costs 1 (the if itself) + count(then) + 1 for the
// Skip the IR parser synthesises for the missing else -- not just 1 + count
// (then). Here count(then) = 1 (a single `:=`), so n = 1 + 1 + 1 = 3.
// assert: ( atomic 0 1 2 3 )
module top;
  reg a, b;
  initial if (a == 1'b1) b = 1'b1;
endmodule
