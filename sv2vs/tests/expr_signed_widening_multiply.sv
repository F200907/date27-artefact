// Both halves of the lowering at once, and the shape that needs them: a
// multiply is width-sensitive (the product's upper bits survive), so its
// operands come out at the context's 32 bits, and both are signed, so what
// fills those bits is each operand's own top bit. -2 * 3 is -6, which at 32
// bits is 32'hfffffffa; at 8 bits it is 8'hfa, and zero-extending *that* gives
// 32'h000000fa.
//
// `*` is not among the operators a signed operand is refused to: at one width
// two's complement multiplication is bit-for-bit the unsigned one, and the
// widening is exactly where that stops being true -- which is what this
// emission now says out loud.
// assert: ( * ( concat ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) ( select 32'sb111 32'sb111 t.a ) t.a ) ( concat ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) ( select 32'sb111 32'sb111 t.b ) t.b ) )
module t;
  reg signed [7:0] a, b;
  reg [31:0] p;
  initial begin
    a = -2; b = 3;
    p = a * b;
    if (p !== 32'hfffffffa) $display("FAILED"); else $display("PASSED");
  end
endmodule
