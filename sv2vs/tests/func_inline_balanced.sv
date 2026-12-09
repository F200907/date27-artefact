// Function calls are inlined and hoisted as ( ls <expansion> <stmt> ) before
// the enclosing statement. Unbalanced parens here is a bug that shipped twice;
// the lint pass catches it, these asserts pin the shape.
// assert: ( ls
// assert: top.dbl.dbl
module top;
  reg [7:0] y;
  function [7:0] dbl(input [7:0] a);
    dbl = a + a;
  endfunction
  initial begin
    if (y == 8'd0) y = dbl(8'd2);
  end
endmodule
