// The `for` reading of the same shape: under `--loops` a `for` is the `while`
// its header describes, with the init leg before it and the step leg at the
// end of its body. Six positions:
//   1 `i = 0`,  2 the guard,  3 the delay,  4 `count = count + 1`,
//   5 `i = i + 1` (the step leg),  6 the loop exit.
module top;
  reg [3:0] i;
  reg [7:0] count;
  initial begin
    for (i = 4'd0; i < 4'd3; i = i + 4'd1) begin
      #1 count = count + 8'd1;
    end
  end
endmodule
