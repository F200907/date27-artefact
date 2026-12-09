// flags: --loops
// Under --loops, `forever` has no guard and no exit, so it costs no position of its own
// — the body is the whole loop. This is the shape every `forever` in the
// corpus actually has (a clock generator), and the `#10` is what keeps it
// from being a zero-delay spin: the process parks, so time advances.
// assert: ( forever ( delay 32'sb1010 ( := top.clk ( ~ top.clk ) ) ) )
module top;
  reg clk;
  initial begin
    clk = 1'b0;
    forever #10 clk = ~clk;
  end
endmodule
