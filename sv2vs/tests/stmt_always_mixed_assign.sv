// Under the relaxed subset one block may mix `=` and `<=`:
// classification no longer reads the assignment operator, so there is nothing
// left to be ambiguous about.
// assert: ( always ( event ( top.c ) ( ls ( := top.a top.c ) ( <= top.b top.c )
module top;
  reg a, b, c;
  always @(c) begin
    a = c;
    b <= c;
  end
endmodule
