// The case expression and every item share a common comparison width that
// slang settles on before this code ever sees them (item.expressions[k] is
// already the wider type), so a narrower item's extension bits arrive as
// known zeros -- MASK compares them (bit 1), it does not mask them out.
// assert: ( === ( & top.x 4'b1110 ) 4'b0 )
module top;
  reg [3:0] x;
  reg y;
  initial begin
    x = 4'b0000;
    casez (x)
      2'b0?: y = 1'b1;
      default: y = 1'b0;
    endcase
  end
endmodule
