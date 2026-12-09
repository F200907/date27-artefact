// A negative elaboration-time constant folds to `-4'sb1000` via slang's
// toString: negation is an operator in the grammar's `expr`, but `value`
// (what a folded constant spells) has no leading sign at all. That spelling
// used to be rejected; the same value now goes out as its two's
// complement at the parameter's own width -- `-4'sb1000` is -8, whose 4-bit
// pattern is 1000, so this is the one value that reads the same either way and
// still could not be spelled before.
// assert: 4'sb1000
// deny: -4
module top;
  parameter signed [3:0] p = -4'sb1000;
  reg [3:0] y;
  initial y = p;
endmodule
