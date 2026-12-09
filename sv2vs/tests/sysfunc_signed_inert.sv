// The three inert shapes from the whole-context scan. Only one corpus
// file actually flips on them (testcases/pr2723712.v, the `>>` shape);
// br1019.v and signed5.v each drop their cited cast but still fail on an
// unrelated second defect, so this file is where the other two shapes are
// pinned down. A $signed/$unsigned cast is dropped, emitting its operand
// directly, when its
// enclosing self-determined subtree has no width extension anywhere in it.
// Magnitude-sensitive operators (/, %, >>>, a relational) used to poison the
// subtree too; they now record the cast's effect in their own head
// (tests/sysfunc_signed_cast_discharged.sv), so what is left of the condition
// is the widening half, which sysfunc_signed.sv still pins as rejected.
//   - `u`: an identity assign (`assign`-like `:=` here), equal width.
//   - `eq`: `!==` doesn't care about interpretation, and both sides are
//     already 4 bits, so no widening conversion is inserted either.
//   - `shifted`: `>>` is always logical regardless of operand signedness, and
//     the shift amount is self-determined (LRM 11.6.4) -- both casts drop.
// assert: ( := top.u top.value )
// assert: ( !== top.a 4'b1100 )
// assert: ( >> top.a top.b )
module top;
  reg [3:0] value;
  reg [3:0] u;
  reg [3:0] a;
  reg [2:0] b;
  reg [3:0] shifted;
  reg eq;
  initial begin
    u = $unsigned(value);
    eq = ($signed(a) !== 4'b1100);
    shifted = $signed(a) >> $signed(b);
  end
endmodule
