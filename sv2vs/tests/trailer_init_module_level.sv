// A module-level declaration initializer
// becomes its own ( init <var> <value> ) form -- a separate trailer rather
// than a suffix on ( declared ), so the declared/inputs productions and every
// existing golden are untouched. The value is a literal, never an expression:
// the consumer's `value` rule has no room for one, so `P + 1` must arrive
// already folded.
// assert: ( init top.a 1'b1 )
// assert: ( init top.p 8'b100 )
// deny: ( init top.n
module top;
  parameter P = 3;
  logic       a = 1'b1;
  logic [7:0] p = P + 1;
  logic       n;
  initial n = a & p[0];
endmodule
