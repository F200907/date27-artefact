// The same LRM 11.6.1 rule seen through a shift, which keeps the *left*
// operand's width: the 1-bit `1'b1` is widened to the assignment's 32 bits
// before shifting, so the bit survives at position 3. Emitted narrow it shifts
// straight out of a 1-bit word and `foo` is 0, which is what made
// `testcases/pr1794362.v` a measured wrong verdict. A constant operand needs
// no extension spelled in front of it -- the widened literal is a literal.
// assert: ( := t.foo ( << 32'b1 32'sb11 ) )
module t;
  reg [31:0] foo;
  initial begin
    foo = 1'b1 << 3;
    if (foo !== 32'd8) $display("FAILED"); else $display("PASSED");
  end
endmodule
