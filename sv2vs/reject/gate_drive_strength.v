// expect: gate drive strength
// Strengths only matter when they arbitrate between drivers, which the IR
// has no form for.
module top(input a, input b, output o);
  and (strong1, pull0) g (o, a, b);
endmodule
