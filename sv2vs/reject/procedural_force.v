// expect: procedural continuous assignment (`force`)
// LRM 10.6: `force`/`release`/`assign`/`deassign` override the driver
// hierarchy for a while, which the IR's one-driver-per-name model has no state
// for. All four spell the same refusal so a cause census counts them once.
module top;
  reg a;
  initial begin
    a = 1'b0;
    force a = 1'b1;
  end
endmodule
