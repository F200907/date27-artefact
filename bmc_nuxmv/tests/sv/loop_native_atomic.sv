// A native `while` (`--loops`) whose body parks, so the full-body
// `( atomic … )` set `--simulator-order` emits is *not* a divergence: the back
// edge passes through the `#1`, which contributes no in-run successor. Here to
// pin sv2vs's hand-counted position total for the loop forms against the
// encoder's `Flattener::place` — five positions:
//   1 `i = 0`,  2 the guard,  3 the delay,  4 `i = i + 1`,  5 the loop exit.
module top;
  reg [3:0] i;
  initial begin
    i = 4'd0;
    while (i < 4'd3) begin
      #1 i = i + 4'd1;
    end
  end
endmodule
