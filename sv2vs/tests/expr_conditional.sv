// ( ? c a b ) with no extra parens around the operator (grammar: conditional).
// assert: ( ? top.c
module top;
  reg c; reg [1:0] y;
  initial begin c = 1'b1; y = c ? 2'b01 : 2'b10; end
endmodule
