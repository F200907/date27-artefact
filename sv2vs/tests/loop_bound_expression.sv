// A bound that is a constant *expression* rather than a literal or a name.
// `(1<<2)` is as known at translation time as `4` is; it used to be refused
// because the leg parser matched an IntegerLiteral or a NamedValueExpression
// and nothing else. `signed8`, `pr1875866` and `pr1875866b` are three corpus
// files whose bounds are a shift, a negated literal and `stages - 1`.
// assert: ( ls ( := top.i 32'b0 ) ( := ( select 32'sb0 32'sb0 top.m ) 1'b1 ) ( := top.i 32'b1 ) ( := ( select 32'sb1 32'sb1 top.m ) 1'b1 ) ( := top.i 32'b10 ) ( := ( select 32'sb10 32'sb10 top.m ) 1'b1 ) ( := top.i 32'b11 ) ( := ( select 32'sb11 32'sb11 top.m ) 1'b1 ) ( := top.i 32'b100 ) )
module top;
  reg [3:0] m;
  integer i;
  initial for (i = 0; i < (1<<2); i = i + 1) m[i] = 1'b1;
endmodule
