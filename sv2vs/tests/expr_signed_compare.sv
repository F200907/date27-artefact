// Was reject/signed_compare.v, the file that made the case for the refusal:
// this comparison is false in Verilog (-1 < 1) and true under an unsigned
// reading (255 >= 1), so emitting `>=` here was a wrong BMC verdict rather
// than a lost feature. The operator gets a signed head instead of a refusal, and `>=s` is what the encoder lowers through nuXmv's
// `signed()` cast.
//
// Per LRM 11.8.1 the head is chosen from *both* propagated operand types, so
// this file only says what happens when both are signed;
// expr_signed_declaration.sv holds the other half (`s >= u` stays `>=`).
// assert: ( if ( >=s top.vala top.valb ) ( assert 0 ) ( assert 1 ) )
// deny: ( >= top.vala
module top;
  reg signed [7:0] vala, valb;
  initial begin
    vala = -1;
    valb = 1;
    if (vala >= valb) $display("FAILED");
    else $display("PASSED");
  end
endmodule
