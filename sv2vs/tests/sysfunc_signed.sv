// $signed/$unsigned are value-returning, but `call` is a STATEMENT in the
// grammar -- there is no call expression. Emitting `( call signed x )` here
// put a statement in expression position, and dropping the wrapper would lose
// the cast, so a value-returning system function is rejected until it can be
// lowered faithfully. `n` is a variable, so the elaboration-time fold (see
// sysfunc_bits.sv) cannot resolve the cast away here -- unlike
// testcases/signed9.v, where the operand is a constant parameter.
//
// The shape is a *widening* one (32 -> 64) rather than the `$signed(n) /
// $signed(d)` this file used to carry, and widening is now the *only*
// half this message still owns: a magnitude-sensitive operator now carries the
// signedness in its own head, so that shape translates
// (tests/sysfunc_signed_cast_discharged.sv) instead of arriving here. What a
// widening cast decides is which bits get *added*, which no operator head
// records, so it stays non-inert (markInertCasts).
//
// The `& w` is what keeps it owning it: LRM 11.8.1 makes the propagated type
// unsigned as soon as one operand is, so the widening extends with zeros and
// the conversion is still transparent (reject/signed_widening.v is the case
// where it is not, and that check runs first because the conversion node sits
// above the call).
// expect: $signed in expression position
module top;
  reg [31:0] n;
  reg [63:0] q, w;
  initial begin n = 32'd8; q = $signed(n) & w; end
endmodule
