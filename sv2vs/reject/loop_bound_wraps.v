// expect: trip count exceeds
// `i` is four bits and the bound is a 32-bit literal, so `i < 16` compares a
// zero-extended `i` against 16 and is true for every value `i` can hold: the
// loop runs forever. The header still folds -- each leg evaluates -- which is
// exactly why the cap has to exist. Reading the legs as an operator and two
// constants used to give this loop 16 iterations, because the fold was written
// by hand and did not carry the widths the LRM gives the comparison.
module top;
  reg [7:0] acc;
  reg [3:0] i;
  initial begin
    acc = 8'd0;
    for (i = 0; i < 16; i = i + 1) acc = acc + 8'd1;
  end
endmodule
