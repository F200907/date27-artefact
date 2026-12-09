// Two continuous assigns on one `wire`: each becomes its own driver ghost
// `<net>._d<k>`, and a synthesised block resolves them with the `( resolve
// wire ... )` head. The head and not an inlined formula because LRM 6.6's
// tables all distinguish x from z, and whether the model does is the
// encoder's `XzMode`, not something visible here.
// assert: ( block 0 ( assign top.w._d0 top.a ) )
// assert: ( block 1 ( assign top.w._d1 top.b ) )
// assert: ( block 3 ( assign top.w ( resolve wire top.w._d0 top.w._d1 ) ) )
// the resolved net keeps its own name; nothing writes it but the resolution
// deny: ( assign top.w top.a )
// deny: ( assign top.w top.b )
module top;
  reg a, b;
  wire w;
  assign w = a;
  assign w = b;
  initial begin a = 1'b0; b = 1'b1; end
endmodule
