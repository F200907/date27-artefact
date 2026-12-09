// Resolution is per bit (LRM 6.6.1), so nothing here is sized by the net's
// width: the head carries no fallback literal, and drivers agreeing on some
// bits and not others leave the agreeing bits alone.
// assert: ( assign top.w ( resolve wire top.w._d0 top.w._d1 ) )
// deny: 4'bxxxx
module top;
  reg [3:0] a, b;
  wire [3:0] w;
  assign w = a;
  assign w = b;
  initial begin a = 4'b0011; b = 4'b0111; end
endmodule
