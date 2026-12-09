// A single-output gate array slices each terminal wider than the one-bit
// port per element, so this is four assigns over matching bit positions.
// assert: ( assign ( select 32'sb0 32'sb0 top.o ) ( & ( select 32'sb0 32'sb0 top.a ) ( select 32'sb0 32'sb0 top.b ) ) )
// assert: ( assign ( select 32'sb11 32'sb11 top.o ) ( & ( select 32'sb11 32'sb11 top.a ) ( select 32'sb11 32'sb11 top.b ) ) )
module top(input [3:0] a, input [3:0] b, output [3:0] o);
  and g[3:0] (o, a, b);
endmodule
