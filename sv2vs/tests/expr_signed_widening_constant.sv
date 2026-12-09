// A widening whose operand is constant needs no extension emitted at all: the
// conversion *is* a constant, and it is emitted as the 64 bits 11.8.3 gives it.
// The spelling is the point here -- slang hands the value back as `-64'sb1`,
// which the grammar's unsigned `value` production cannot carry, and the
// operand on its own is worse (`-32'sb1`). The bits go out unsigned, which
// they can because this is the one constant already at the width its context
// gave it: a literal's `s` flag is there for the encoder to rebuild the bits
// with when it widens one, and there is nothing here left to widen.
// assert: ( := top.w 64'b1111111111111111111111111111111111111111111111111111111111111111 )
module top;
  reg [63:0] w;
  initial begin
    w = 32'shffffffff;
    if (w !== 64'hffffffffffffffff) $display("FAILED"); else $display("PASSED");
  end
endmodule
