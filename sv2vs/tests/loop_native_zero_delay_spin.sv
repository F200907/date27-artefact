// flags: --loops
// A loop with no exit and no timing control is a zero-delay spin — the
// process is permanently ready, so time never advances. Emitted rather than
// refused: the IR says exactly what the source says and the encoder models it
// faithfully, so a bounded proof over such a design comes out *vacuous*
// (`assert reached=no`) rather than wrong. The warning is the only place the
// offending block can be named, since by the time the encoder sees it there
// is no source location left.
// warn: loop with no exit and no timing control
// assert: ( forever ( := top.x ( ~ top.x ) ) )
module top;
  reg x;
  initial begin
    forever x = ~x;
  end
endmodule
