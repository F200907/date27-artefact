// flags: --loops
// A `for` needs no IR head of its own — it is the `while` its header
// describes, with the init leg before the loop and the step leg at the end of
// the body (LRM 1800-2023 12.7.1's order exactly). Nothing is invented: the
// legs write a variable the source declares, which is what separates a `for`
// from a `repeat` count.
//
// Under `--loops` this holds for a *foldable* header too, as here: the flag
// means one reading of a loop, not "native unless I could unroll it".
// assert: ( ls ( := top.i 4'b0 ) ( while ( < top.i 4'b11 ) ( ls ( := top.n ( + top.n 8'b1 ) ) ( := top.i ( + top.i 4'b1 ) ) ) ) )
module top;
  reg [3:0] i;
  reg [7:0] n;
  initial begin
    for (i = 4'd0; i < 4'd3; i = i + 4'd1) n = n + 8'd1;
  end
endmodule
