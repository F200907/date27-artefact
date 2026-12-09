// A *block-local* declaration initializer stays a statement at its
// declaration site and must not also become an ( init ) -- both paths reach
// VerySmol::handle(VariableSymbol), because slang adds a procedural block's
// StatementBlockSymbol as a member of the InstanceBody, so without the
// module-scope guard the initializer would be applied twice.
// assert: ( := top.r 1'b1 )
// deny: ( init top.r
module top;
  reg q;
  initial begin : blk
    reg r = 1'b1;
    q = r;
  end
endmodule
