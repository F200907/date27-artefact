// expect: gate delay
// The `assign` block the gate lowers to has no timing slot -- the same reason
// a continuous assign with a delay is refused.
module top(input a, input b, output o);
  and #3 g (o, a, b);
endmodule
