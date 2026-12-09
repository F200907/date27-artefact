// A basic gate lowers to a continuous assign, so its output terminal is a
// driver like any other and takes part in resolution rather than being
// refused.
// assert: ( block 0 ( assign top.w._d0 ( & top.a top.b ) ) )
// assert: ( block 1 ( assign top.w._d1 ( | top.a top.b ) ) )
// assert: ( block 2 ( assign top.w ( resolve wire top.w._d0 top.w._d1 ) ) )
module top(input a, input b);
  wire w;
  and g1 (w, a, b);
  or  g2 (w, a, b);
endmodule
