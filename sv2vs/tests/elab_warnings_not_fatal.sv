// The positive side of the elaboration-diagnostic gate: only
// `isError()` diagnostics are fatal. slang's default severity for the lint
// family below is Warning -- WidthTruncate, WidthExpand, IntBoolConv,
// CaseDefault -- because each one is *legal* SystemVerilog with defined
// semantics, and between them they cover 76 + 38 + 16 + 22 occurrences of the
// corpus. Making them fatal would reject a third of everything that
// translates today, so this file is the contract that they do not.
// Each literal keeps its own width here; how a narrower target consumes it is
// the encoder's assignment rule, not this file's subject.
// assert: ( := top.n 8'b11111111 )
// assert: ( := top.w 4'b1111 )
// assert: ( if top.n ( := top.w 32'sb1 ) )
// assert: ( if ( === top.n 4'b0 ) ( := top.w 32'sb0 ) )
module top;
  reg [3:0] n;
  reg [7:0] w;
  initial begin
    n = 8'hff;      // WidthTruncate
    w = 4'hf;       // WidthExpand
    if (n) w = 1;   // IntBoolConv
    case (n)        // CaseDefault
      4'h0: w = 0;
    endcase
  end
endmodule
