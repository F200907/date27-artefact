// expect: loop variable also drives a nested loop
// Two loops over one variable are fine in sequence (loop_variable_shared.sv),
// but nesting them is not, and the emitted writes do not change that — they sharpen
// it. The inner loop erases the outer binding on the way out and emits its own
// exit value (2), while the outer fold goes on substituting the outer value
// into `seen = i` after it. The IR would then hold a write of 2 and a read of
// 0 for the same variable at the same point.
module top;
  reg [3:0] seen;
  integer i;
  initial for (i = 0; i < 3; i = i + 1) begin
    for (i = 0; i < 2; i = i + 1) seen = i[3:0];
    seen = i[3:0];
  end
endmodule
