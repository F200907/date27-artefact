// {N{e}} has no IR form; it is lowered to N repeated concat operands.
// assert: concat
// deny: {
module top;
  reg a; reg [2:0] y;
  initial begin a = 1'b1; y = {3{a}}; end
endmodule
