// Which contexts a context-determined widening does *not* change. Every
// statement below puts 8-bit operands in a 32-bit assignment context, so
// IEEE 1800-2023 11.6.1 widens them and slang inserts the same
// ConversionExpression the IR drops -- but for these operators zero-extending
// and then truncating leaves every bit alone, so the narrow IR is faithful and
// nothing is refused. The refusals are in
// expr_context_width_{add,shift,neg,not}.sv.
// assert: ( := top.wide ( & top.a top.b ) )
// assert: ( := top.wide ( < top.a top.b ) )
// assert: ( := top.wide ( && top.a top.b ) )
// assert: ( := top.wide ( u^ top.a ) )
// assert: ( := top.wide ( concat top.a top.b ) )
// assert: ( := top.wide ( select 32'sb11 32'sb0 top.a ) )
// a right shift only ever drops bits, so the extra width above the top bit
// cannot hold anything: unaffected, unlike `<<`
// assert: ( := top.wide ( >> top.a 32'sb1 ) )
// and the width-sensitive operators pass untouched wherever the context adds
// no width -- same width on both sides, or a narrow target
// assert: ( := top.wide ( + top.w top.y ) )
// assert: ( := top.wide ( ~ top.w ) )
// assert: ( := top.narrow ( + top.a top.b ) )
// assert: ( := top.narrow ( ~ top.a ) )
module top;
  reg [31:0] wide, w, y;
  reg [7:0] a, b, narrow;

  initial begin
    wide = a & b;
    wide = a < b;
    wide = a && b;
    wide = ^a;
    wide = {a, b};
    wide = a[3:0];
    wide = a >> 1;
    wide = w + y;
    wide = ~w;
    narrow = a + b;
    narrow = ~a;
  end
endmodule
