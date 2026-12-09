// $bits(x) on a statically-known type is a genuine elaboration-time
// constant, so visitCall folds it away rather than rejecting it,
// the same fold visitNamedValue applies to enum/param reads. The fold is
// deliberately general -- any value-returning system call slang can resolve
// at elaboration -- not a $bits special case; a call on a genuine runtime
// value still evaluates .bad() and falls through to the reject chain, which
// is what keeps sysfunc_signed.sv rejecting.
// assert: ( := top.r 32'sb100000 )
module top;
  reg [31:0] x;
  reg [31:0] r;
  initial r = $bits(x);
endmodule
