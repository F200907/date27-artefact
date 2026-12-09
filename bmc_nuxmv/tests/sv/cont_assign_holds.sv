// Continuous-assign path, holding half.
// `y` is only ever x (initial) or the 1 the assign drives, never 0.
// Twin: cont_assign_violated.sv (same design, assertion negated).
module top;
  logic y;
  assign y = 1'b1;
  initial assert (y !== 1'b0);
endmodule
