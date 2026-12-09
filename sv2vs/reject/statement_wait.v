// expect: `wait`
// A level-sensitive `wait (c)` parks until c is true at any time, which the
// IR's `event` (a change, evaluated at the trigger) cannot express.
module top;
  reg c;
  initial begin
    c = 1'b0;
    wait (c);
  end
endmodule
