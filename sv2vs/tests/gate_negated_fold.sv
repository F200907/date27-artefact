// nand/nor/xnor negate the whole fold, not each operand.
// assert: ( assign top.o ( ~ ( & top.a ( & top.b top.c ) ) ) )
// deny: ( & ( ~
module top(input a, input b, input c, output o);
  nand g (o, a, b, c);
endmodule
