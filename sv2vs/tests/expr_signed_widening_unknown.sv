// The fill bit is a *value*, not a computation: IEEE 1800-2023 11.8.2 extends
// with the sign bit itself, so a `z` sign bit fills with `z` and an `x` one
// with `x`. That is the whole reason the fill is a replication rather than the
// shorter `-(sign_bit)`: negation is arithmetic, and 11.4.3 makes one unknown
// operand bit poison the entire result word, so the three added bits would come
// out `x` and `y` would be `4'bxxxz` where the standard asks for `4'bzzzz`.
// `concat` forwards each bit as it stands (11.4.12), which is right for `0`,
// `1`, `x` and `z` alike.
//
// The default x/z merge hides the difference -- both spellings answer this
// `!==` the same way -- so it is `vs_bmc --split-xz` that the corpus's
// `extend.v` moves under, and this test pins the emission rather than a verdict.
// assert: ( := top.y ( concat ( select 32'sb0 32'sb0 top.xs ) ( select 32'sb0 32'sb0 top.xs ) ( select 32'sb0 32'sb0 top.xs ) top.xs ) )
// deny: ( - ( concat
module top;
  reg signed xs;
  reg [3:0] y;
  initial begin
    xs = 1'bz;
    y = xs;
    if (y !== 4'bzzzz) $display("FAILED"); else $display("PASSED");
  end
endmodule
