// flags: --loops
// Under --loops, `while` becomes the IR's own `( while … )` — a back edge in the
// position graph, with no copy count and so no exhaustion assert. The guard
// is re-read every iteration, which is the whole reason it is a loop and not
// the guarded `if` the bounded unrolling used to spell it as.
// assert: ( while ( < top.i 4'b11 ) ( := top.i ( + top.i 4'b1 ) ) )
// deny: assert 1'b0
module top;
  reg [3:0] i;
  initial begin
    i = 4'd0;
    while (i < 4'd3) begin
      i = i + 4'd1;
    end
  end
endmodule
