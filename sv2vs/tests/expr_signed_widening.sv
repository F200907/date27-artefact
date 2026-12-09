// IEEE 1800-2023 11.8.2: propagation converts an operand to the propagated
// type and size, and "if the operand shall be extended, then it shall be
// sign-extended only if the propagated type is signed". Both operands here are
// signed, so the propagated type is (11.8.1) signed and `s` reaches `===` as
// 32'hffffffff -- `c` is 1. Encoder decision B2 reads every IR value unsigned,
// so an extension left to the encoder is an extension with zeros and this
// comparison would answer 0; the fill is therefore emitted here, and it is the
// operand's own top bit rather than a constant.
//
// The fill is 24 copies of that bit, the IR having no replication head. The
// shorter spelling -- negating the bit at the fill's width, all ones for a set
// bit and zeros for a clear one -- names `top.s` twice instead of 24 times, but
// arithmetic poisons its whole result word on any unknown operand bit (11.4.3),
// so a `z` top bit would fill with `x` where 11.8.2 asks for `z`. `concat`
// forwards each bit as it stands, so this one is right for all four values.
//
// Neither neighbouring check would have caught this: the context-width rule
// exempts `===` (its operands are context-determined among themselves, which
// the self-determined `max` already gives -- true for zero-extension only), and the
// magnitude-sensitive-operator rule does not cover `===`, which never reads a
// magnitude. It just needs the other 24 bits to be ones.
// assert: ( := top.c ( === ( concat ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) top.s ) top.t ) )
// deny: ( - ( concat
module top;
  reg signed [7:0] s;
  reg signed [31:0] t;
  reg c;
  initial begin
    s = -1;
    t = -1;
    c = (s === t);
    if (c !== 1'b1) $display("FAILED"); else $display("PASSED");
  end
endmodule
