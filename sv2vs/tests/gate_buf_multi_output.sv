// buf/not take the single input LAST and may drive several outputs (LRM
// 28.5), so this is two assign blocks over one input, not one. buf is a
// double negation (Table 28-3: z -> x), not is a single one.
// assert: ( assign top.o1 ( ~ ( ~ top.i ) ) )
// assert: ( assign top.o2 ( ~ ( ~ top.i ) ) )
// assert: ( assign top.o3 ( ~ top.i ) )
module top(input i, output o1, output o2, output o3);
  buf b (o1, o2, i);
  not n (o3, i);
endmodule
