// `for (integer i = 0; …)` declares its variable in slang's `loopVars` and
// leaves `initializers` empty; it is the same canonical loop as `for (i = 0;
// …)`, and folds to the same writes. The refusal it used to hit was syntactic,
// not semantic. The declaration is still lowered at its own site, so the loop
// variable's first write appears twice -- once for the declaration's
// initializer, once for the unroller's first iteration -- and both say 0.
// assert: ( ls ( := top.i 32'sb0 ) ( ls ( := top.i 32'b0 ) ( := ( select 32'sb0 32'sb0 top.m ) 1'b1 ) ( := top.i 32'b1 ) ( := ( select 32'sb1 32'sb1 top.m ) 1'b1 ) ( := top.i 32'b10 ) ) )
module top;
  reg [3:0] m;
  initial begin
    for (integer i = 0; i < 2; i = i + 1) m[i] = 1'b1;
  end
endmodule
