// An *unnamed* generate block still names its scope: LRM 27.4 gives it
// `genblk<n>`, counted per construct within the enclosing scope, so the loop
// is genblk1 and the conditional after it genblk2.
//
// The reference to `clk` is the other half of the contract: it is declared
// outside the generate block, so it keeps its own name there. A flat name
// comes from the symbol's *declaring* scope, never from the live one.
// assert: ( declared top.clk[1] top.genblk1.0.r[1] top.genblk1.1.r[1] top.genblk2.s[1] )
// assert: ( always ( event ( top.clk ) ( := top.genblk1.0.r 1'b1 ) ) )
// assert: ( always ( event ( top.clk ) ( := top.genblk2.s 1'b0 ) ) )
// deny: top.genblk1.0.clk
module top;
  reg clk;
  generate
    genvar i;
    for (i = 0; i < 2; i = i + 1) begin
      reg r;
      always @(clk) r = 1'b1;
    end
    if (1) begin
      reg s;
      always @(clk) s = 1'b0;
    end
  endgenerate
endmodule
