// The ordinary header is unchanged by the identity check: init, bound and
// step all name `i`, and the loop still unrolls to exactly three folded
// iterations. The golden layer covers this too; this test makes the contract
// legible next to reject/loop_step_wrong_variable.v and
// reject/loop_stop_wrong_variable.v, which are the same header with one leg
// renamed.
// sv2vs interleaves the write the fold replaces, so the three bodies are now
// separated by the four values `i` takes — 0, 1, 2 and the 3 it exits with.
// assert: ( ls ( := top.i 32'b0 ) ( := top.acc ( + top.acc 8'b1 ) ) ( := top.i 32'b1 ) ( := top.acc ( + top.acc 8'b1 ) ) ( := top.i 32'b10 ) ( := top.acc ( + top.acc 8'b1 ) ) ( := top.i 32'b11 ) )
module top;
  reg [7:0] acc;
  integer i;
  initial begin
    acc = 8'd0;
    for (i = 0; i < 3; i = i + 1) acc = acc + 8'd1;
  end
endmodule
