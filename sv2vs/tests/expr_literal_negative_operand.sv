// A signed-and-negative literal written *in an expression* (not folded from a
// parameter, which is expr_literal_negative.sv's path) is spelled by slang as
// `-8'sb1`: a leading sign the grammar's `value` production has no production
// for, and a minimised magnitude that no longer carries the width. That
// spelling used to be refused; it is re-spelled instead, as the
// two's complement of the same value at the same width -- identical bits, and
// a form the grammar has had all along. The `s` marker is kept, because it is
// what makes the encoder sign-extend the literal if it ever widens one.
// assert: 8'sb11111111
// deny: -8
module top;
  reg [7:0] a;
  reg c;
  initial begin a = 8'h0f; c = (a === 8'sb11111111); end
endmodule
