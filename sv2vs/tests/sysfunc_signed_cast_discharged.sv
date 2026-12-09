// The load-bearing $signed cast -- the one the inertness proof could not
// discharge, because a magnitude-sensitive operator is exactly where the
// cast's choice changes the answer. The operator records that choice
// itself: slang has already propagated the cast's signedness into the operand
// types visitBinaryOp reads, so the head comes out signed and the cast has
// nothing left to carry. Both `call signed` and the refusal are gone.
//
// The `signed-unsigned-random` corpus shape: unsigned variables made signed
// at the point of use, then divided.
// assert: ( := top.q ( /s top.n top.d ) )
// assert: ( := top.r ( %s top.n top.d ) )
// assert: ( := top.lt ( <s top.n top.d ) )
// deny: call signed
module top;
  reg [31:0] n, d, q, r;
  reg lt;
  initial begin
    n = 32'hfffffff8;
    d = 32'd2;
    q = $signed(n) / $signed(d);
    r = $signed(n) % $signed(d);
    lt = $signed(n) < $signed(d);
  end
endmodule
