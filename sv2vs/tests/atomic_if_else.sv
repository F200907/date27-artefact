// flags: --simulator-order
// #32 S6: an if/else costs 1 (the if) + count(then) + count(else), with no
// synthesised Skip since both arms are real. Here both arms are a single
// `:=`, so n = 1 + 1 + 1 = 3 -- same total as atomic_if_no_else.sv's
// else-less if, but composed differently (no synthesised Skip here).
// assert: ( atomic 0 1 2 3 )
module top;
  reg a, b;
  initial begin
    if (a == 1'b1) b = 1'b1;
    else b = 1'b0;
  end
endmodule
