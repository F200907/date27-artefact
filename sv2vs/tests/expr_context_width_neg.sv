// Unary minus is the one unary operator the width reaches: negating at 32 bits
// fills the upper 24 with the borrow (32'hffffffff), negating at 8 and then
// zero-extending gives 32'h000000ff. Same lowering, separate path -- the
// widening is materialized from visitUnaryOp, not visitBinaryOp.
// assert: ( := t.foo ( - ( concat 24'b000000000000000000000000 t.a ) ) )
module t;
  reg [31:0] foo;
  reg [7:0] a;
  initial begin
    a = 8'h01;
    foo = -a;
    if (foo !== 32'hffffffff) $display("FAILED"); else $display("PASSED");
  end
endmodule
