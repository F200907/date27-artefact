// The net kind rides on the head. `wand` and `wire` differ only in which of
// 6.6's tables the encoder applies; nothing about the emitted IR but this
// keyword changes.
// assert: ( block 0 ( assign top.w._d0 top.a ) )
// assert: ( block 1 ( assign top.w._d1 top.b ) )
// assert: ( block 3 ( assign top.w ( resolve wand top.w._d0 top.w._d1 ) ) )
module top;
  reg [3:0] a, b;
  wand [3:0] w;
  assign w = a;
  assign w = b;
  initial begin a = 4'b0011; b = 4'b0101; end
endmodule
