// Two things the `**` head does *not* have to carry.
//
// A power both of whose operands fold is still a literal: emitting the head
// would hand the encoder an unrolling for an answer already known here.
//
// A *signed* exponent is refused (`reject/power_signed_exponent.v`) because
// Table 11-4 gives a negative one its own answers, but a constant exponent
// whose sign bit is clear has nothing for the sign to change — the same
// exemption made for widening conversions. Without it an ordinary decimal
// literal, which 11.8.1 makes signed, would refuse every `x ** 3` in the
// corpus; `testcases/br_gh9.v` is the witness, and its 27 significant bits are
// what the encoder's stage count follows.
// assert: ( := t.r 32'sb1000 )
// assert: ( := t.r ( ** t.x 32'sb111010110111100110100010101 ) )
module t;
  localparam K = 3;
  reg [5:0] r, x;
  initial begin
    x = 3;
    r = 2 ** K;
    if (r !== 6'd8) $display("FAILED");
    r = x ** 123456789;
    if (r !== 6'b110011) $display("FAILED"); else $display("PASSED");
  end
endmodule
