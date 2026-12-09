// flags: --star-is-comb
// The event control has to *be* the body. In `always begin @* S; end`
// the block's body is a statement list, so dropping the control would not
// leave always_comb's run-then-wait shape -- it would change where the process
// resumes. Converted only when block.getBody() is itself the TimedStatement.
// assert: ( always ( event ( top.a ) ( := top.c top.a ) ) )
// deny: always_comb
module top;
  logic a, c;
  assign a = 1'b1;
  always begin @* c = a; end
endmodule
