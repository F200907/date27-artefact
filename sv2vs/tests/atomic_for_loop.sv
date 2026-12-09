// flags: --simulator-order
// #32 S6: a zero-iteration `for` loop unrolls to the single write its init leg
// performs, and an N-iteration loop to N bodies interleaved with the N+1
// writes to the loop variable. Neither `ls` costs anything of its own —
// both are non-empty, so each contributes exactly the sum of its children.
//
// Hand derivation:
//   loop 1 (0 iterations): ( ls (:=i) )                  -> 1
//   loop 2 (3 iterations): ( ls (:=i)(:=y) x3 (:=i) )    -> 4 + 3 = 7
//   outer ls wraps [loop1, loop2]:                       -> 1 + 7 = 8
// assert: ( atomic 0 1 2 3 4 5 6 7 8 )
module top;
  reg [3:0] y;
  integer i;
  initial begin
    for (i = 0; i < 0; i = i + 1) y = 4'd1;
    for (i = 0; i < 3; i = i + 1) y = 4'd1;
  end
endmodule
