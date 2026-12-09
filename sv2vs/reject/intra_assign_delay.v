// expect: intra-assignment timing control
// The IR has no form for timing inside an assignment, so `a = #5 b` would
// emit `( := a b )` and drop the delay.
module top;
  reg a, b;
  initial begin
    b = 1'b1;
    a = #5 b;
  end
endmodule
