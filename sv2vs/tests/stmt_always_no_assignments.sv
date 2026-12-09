// An always block need not assign anything: `$display` became `( noop )` in
// The kind comes from the declaration rather than from the
// assignments, so there is nothing to classify. Was reject/no_assignments.v.
// assert: ( always ( event ( top.c ) ( noop ) )
module top;
  reg c;
  always @(c) $display("hello");
  initial c = 1'b0;
endmodule
