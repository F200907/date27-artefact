// An N-ary gate folds its input terminals; the output terminal comes first
// (LRM 28.5).
// assert: ( assign top.o ( & top.a ( & top.b top.c ) ) )
module top(input a, input b, input c, output o);
  and g (o, a, b, c);
endmodule
