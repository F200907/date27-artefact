// A select bound is a position, not a computation: the IR wants a literal
// there. visitNamedValue folds a bare parameter, so the bound that used to
// escape was the arithmetic around it -- `x[P:P-1]` emitted
// ( select 32'sb11 ( - 32'sb11 32'sb1 ) top.x ), structurally valid IR that
// vs_bmc then refused as a *dynamic* bound.
// assert: ( select 32'sb11 32'sb10 top.x )
// assert: ( select 32'sb100 32'sb100 top.y )
// assert: ( select 32'sb101 32'sb101 top.y )
// A procedural for-loop variable is not an elaboration constant, so its
// iteration value has to come from the unroller: both iterations of `y[n+1]`.
// assert: ( select 32'sb1 32'sb1 top.y )
// assert: ( select 32'sb10 32'sb10 top.y )
// A genuinely dynamic bound must still be emitted as an expression, not
// mis-folded to whatever the variable happens to have been assigned.
// assert: ( select top.d top.d top.y )
// deny: ( -
// deny: ( +
// deny: ( *
module top;
  parameter P = 3;
  reg [7:0] x;
  reg [7:0] y;
  reg [1:0] z;
  integer d;
  integer n;
  initial begin
    z = x[P:P-1];
    y[P+1] = 1'b1;
    y[P*2-1] = 1'b0;
    for (n = 0; n < 2; n = n + 1) y[n+1] = 1'b1;
    d = 2;
    y[d] = 1'b1;
  end
endmodule
