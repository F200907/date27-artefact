// A bare `#1;` (no delayed statement) already emits a noop body. Pinned so
// the fix for stmt_ignored_body does not disturb it.
// assert: ( delay 32'sb1 ( noop ) )
module top;
  reg a;
  initial begin a = 1'b0; #1; a = 1'b1; end
endmodule
