// The counterweight to expr_signed_widening{,_assign}.sv: the refusal is about
// the *fill bit*, not about widening and not about the word `signed`, so every
// widening whose new bits are zeros still translates -- which is the common
// case, and the one the unsigned-word model already gets right.
//
// Five shapes, one per way the fill can come out zero:
//   u = a      unsigned source: 11.8.3 sign-extends only a signed right-hand
//              side, whatever the target is
//   t = a      ... including into a *signed* target, which is why the check
//              reads the source's type here and not the conversion's
//   s === u    one unsigned operand makes the propagated type unsigned
//              (11.8.1), so 11.8.2 zero-extends even the signed operand
//   a = t      narrowing: nothing is extended at all
//   w = 3      a signed operand whose sign bit is a known 0: the source
//              sign-extends and the IR zero-extends, and the two agree bit for
//              bit. Half the corpus cost of this check was this shape, mostly
//              as `x = 0` into something wider than 32 bits
// assert: ( := top.u top.a )
// assert: ( := top.t top.a )
// assert: ( := top.c ( === top.s top.u ) )
// assert: ( := top.a top.t )
// assert: ( := top.w 32'sb11 )
module top;
  reg signed [7:0] s;
  reg signed [31:0] t;
  reg [7:0] a;
  reg [31:0] u;
  reg [63:0] w;
  reg c;
  initial begin
    s = -1;
    a = 8'hff;
    u = a;
    t = a;
    c = (s === u);
    a = t;
    w = 3;
  end
endmodule
