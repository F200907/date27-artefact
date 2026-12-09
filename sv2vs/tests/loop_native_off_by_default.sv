// Without `--loops` a `while` is refused exactly as it was before the IR had
// a form for it: the flag adds a reading, it does not change the default one.
// The companion is loop_native_while.sv.
// expect: `while` loop (translated only under --loops)
module top;
  reg [3:0] i;
  initial begin
    i = 4'd0;
    while (i < 4'd3) i = i + 4'd1;
  end
endmodule
