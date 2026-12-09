// The assignment half of the same rule, and the one a "signed target type"
// reading would get wrong: IEEE 1800-2023 11.8.3 extends the right-hand side
// "performing sign extension if, and only if, the type of the right-hand side
// is signed" -- the *left*-hand side's signedness does not enter into it. So a
// signed byte assigned into an unsigned 32-bit variable still sign-extends, and
// `u` is 32'hffffffff where a bare `( := top.u top.s )` would leave the encoder
// to zero-extend to 32'h000000ff.
//
// slang records the context in the conversion's kind (Implicit here,
// Propagated in expr_signed_widening.sv), which is what lets one rule read the
// right type's signedness in each.
// assert: ( := top.u ( concat ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) ( select 32'sb111 32'sb111 top.s ) top.s ) )
module top;
  reg signed [7:0] s;
  reg [31:0] u;
  initial begin
    s = -1;
    u = s;
    if (u !== 32'hffffffff) $display("FAILED"); else $display("PASSED");
  end
endmodule
