// A $display carrying a PASS/FAIL banner is lowered to an assert, but exactly
// ONE statement may come out: two banners in one call used to emit two asserts,
// which under `if` silently reads back as an if-else.
// assert: ( if ( == top.a 1'b1 ) ( assert 1 ) )
// deny: ( assert 1 ) ( assert 0 )
module top;
  reg a;
  initial begin
    a = 1'b0;
    if (a == 1'b1) $display("PASS %s", "FAIL");
  end
endmodule
