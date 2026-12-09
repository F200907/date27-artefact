// An unrolled loop must occupy exactly one statement slot in its parent: the
// bodies used to be spliced in bare, so zero iterations left the parent with no
// statement and n > 1 iterations left it with n. Same arity defect as the
// ignored statements in stmt_ignored_body.sv.
// A zero-iteration loop is not an empty `ls` any more: the init leg still
// runs, so the one write it performs is the loop's whole content.
// assert: ( if ( == top.a 1'b1 ) ( ls ( := top.i 32'b0 ) ) )
// assert: ( delay 32'sb1 ( ls ( := top.i 32'b0 ) ( := ( select 32'sb0 32'sb0 top.m ) 1'b1 )
module top;
  reg [3:0] m;
  reg a;
  integer i;
  initial begin
    a = 1'b0;
    if (a == 1'b1) for (i = 0; i < 0; i = i + 1) m[i] = 1'b1;
    #1 for (i = 0; i < 3; i = i + 1) m[i] = 1'b1;
  end
endmodule
