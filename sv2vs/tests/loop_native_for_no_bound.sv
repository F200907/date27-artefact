// flags: --loops
// A `for` header with no bound has no guard to emit, so it is a `forever`:
// `( while 1'b1 … )` would only spend a position re-testing a constant.
// assert: ( forever ( ls ( delay 32'sb1 ( := top.n ( + top.n 8'b1 ) ) ) ) )
module top;
  reg [7:0] n;
  initial begin
    for (;;) #1 n = n + 8'd1;
  end
endmodule
