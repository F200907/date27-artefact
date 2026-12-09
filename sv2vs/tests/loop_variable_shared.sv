// Two loops over one `i`, the commonest Verilog-2001 idiom there is. Each
// folds its own iterations into its own bodies, and each emits its own writes
// to `i` — so the second loop re-initializing `i` to 0 is a write the IR
// carries, not a value the first loop's fold leaks into it. The selects stay
// literal either way: folding is what keeps the bodies constant, and the
// writes sit alongside it.
// assert: ( := ( select 32'sb0 32'sb0 top.m ) 1'b1 )
// assert: ( := ( select 32'sb1 32'sb1 top.m ) 1'b1 )
// assert: ( := ( select 32'sb0 32'sb0 top.n ) 1'b0 )
// assert: ( := ( select 32'sb1 32'sb1 top.n ) 1'b0 )
// assert: ( ls ( := top.i 32'b0 ) ( := ( select 32'sb0 32'sb0 top.n ) 1'b0 ) ( := top.i 32'b1 ) ( := ( select 32'sb1 32'sb1 top.n ) 1'b0 ) ( := top.i 32'b10 ) )
module top;
  reg [3:0] m;
  reg [3:0] n;
  integer i;
  initial begin
    for (i = 0; i < 2; i = i + 1) m[i] = 1'b1;
    for (i = 0; i < 2; i = i + 1) n[i] = 1'b0;
  end
endmodule
