// LRM 1800-2023 11.4.10: the exponent of `**` is **self-determined**, so the
// result takes the *left* operand's width and every stage of the encoder's
// square-and-multiply truncates to it. The two assignments below are the
// standard's own worked pair (`testcases/pr2823711.v`): inside a concatenation
// `a**b` is 4 bits wide and 15**10 comes out 1, while as the whole right-hand
// side it is 16 bits wide and comes out 0xac61. Computing wide and truncating
// once answers 0xac61 in both places, which is the silent wrong answer the
// widening has to be spelled into the operand to avoid.
//
// The exponent is *not* widened either way: emitting it at the context's width
// would leave the answer alone but cost the encoder one squaring stage per
// added bit.
// assert: ( := t.c ( concat ( ** t.a t.b ) ) )
// assert: ( := t.c ( ** ( concat 12'b000000000000 t.a ) t.b ) )
module t;
  reg [3:0] a;
  reg [5:0] b;
  reg [15:0] c;
  reg pass;
  initial begin
    pass = 1'b1;
    a = 4'hF;
    b = 6'hA;
    c = { a**b };
    if (c !== 16'h0001) pass = 1'b0;
    c = a**b;
    if (c !== 16'hac61) pass = 1'b0;
    if (pass) $display("PASSED"); else $display("FAILED");
  end
endmodule
