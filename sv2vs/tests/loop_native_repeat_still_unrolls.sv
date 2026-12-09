// flags: --loops
// `repeat` is the one loop kind `--loops` does not change. A native one needs
// a counter, and a `repeat` count is not a variable the source declares — the
// translator would have to invent state, which is a bigger decision than
// adding a back edge and was declined. A constant count needs neither: the
// unrolling is exact, so nothing is lost.
// assert: ( ls ( := top.n ( + top.n 8'b1 ) ) ( := top.n ( + top.n 8'b1 ) ) )
// deny: while
module top;
  reg [7:0] n;
  initial begin
    repeat (2) n = n + 8'd1;
  end
endmodule
