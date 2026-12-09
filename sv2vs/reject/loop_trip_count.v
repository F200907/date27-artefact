// expect: trip count exceeds
// A header the evaluator folds perfectly well and whose trip count no unroll
// can hold: `i` walks *away* from the bound, and only meets it again by
// wrapping through 2^32 values. The cap is what stops it -- and it *throws*,
// because an unroll truncated at the cap would be a loop that silently runs
// fewer iterations than the source says. The fold runs the header to
// exhaustion before any body is emitted, so nothing of this loop reaches the
// IR.
module top;
  reg [7:0] acc;
  integer i;
  initial begin
    acc = 8'd0;
    for (i = 0; i < 10; i = i - 1) acc = acc + 8'd1;
  end
endmodule
