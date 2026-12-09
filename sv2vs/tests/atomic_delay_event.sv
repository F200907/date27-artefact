// flags: --simulator-order
// #32 S6: `( delay e s )` costs 1 + count(s); `( event ( items ) s )` costs
// 1 + count(s) too (the event items themselves count 0). Each block here has
// exactly one controlled statement (a single `:=`), so both give n = 1+1 = 2.
// assert: ( atomic 0 1 2 )
// assert: ( atomic 1 1 2 )
module top;
  reg a, clk, b;
  initial #1 a = 1'b1;
  always @(posedge clk) b <= a;
endmodule
