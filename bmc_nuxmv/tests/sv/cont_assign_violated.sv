// Continuous-assign path, violated half.
// Falsifiable *only* after the continuous assign has propagated 1 into `y`:
// while `y` is still x, `y !== 1'b1` is true.
// Twin: cont_assign_holds.sv (same design, assertion negated).
module top;
  logic y;
  assign y = 1'b1;
  initial assert (y !== 1'b1);
endmodule
