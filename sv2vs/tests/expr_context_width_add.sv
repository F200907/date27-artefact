// IEEE 1800-2023 11.6.1: `a + b` is computed at the *assignment's* 32 bits, so
// the carry out of bit 7 survives and `foo` is 32'h100. The IR gives an
// expression its width bottom-up and has no assignment
// context to recover the widening from -- slang records it in a
// ConversionExpression, which has no IR node of its own -- so the extension is
// written into the expression instead: 24 zero bits in front of each operand,
// which is what makes this a 32-bit addition rather than an 8-bit one whose
// carry is truncated away.
// assert: ( := t.foo ( + ( concat 24'b000000000000000000000000 t.a ) ( concat 24'b000000000000000000000000 t.b ) ) )
module t;
  reg [31:0] foo;
  reg [7:0] a, b;
  initial begin
    a = 8'hff; b = 8'h01;
    foo = a + b;
    if (foo !== 32'h100) $display("FAILED"); else $display("PASSED");
  end
endmodule
