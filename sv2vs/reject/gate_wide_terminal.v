// expect: gate terminal wider than one bit
// A gate terminal is one bit (LRM 28.4); slang binds a wider connection
// through a narrowing conversion, which the IR drops -- emitting the operand
// would silently make the assign as wide as the net.
module top(input [3:0] a, input b, output o);
  and g (o, a, b);
endmodule
