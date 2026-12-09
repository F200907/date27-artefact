// Operators must be IR tokens, never slang's C++ enumerator names: 21 files
// once "passed" while emitting things like LogicalImplication.
// The lint pass (unknown operator in expression) is the real check here;
// these asserts pin the lowerings that were wrong.
// assert: ( ~ ( & top.a top.b )
// assert: ( ~ ( | top.a top.b )
// assert: ( ~ ( ^ top.a top.b )
module top;
  reg a, b, y;
  initial begin
    a = 1'b0; b = 1'b1;
    y = ~(a & b);
    y = ~(a | b);
    y = ~(a ^ b);
  end
endmodule
