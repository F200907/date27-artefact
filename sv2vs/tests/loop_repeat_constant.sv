// `repeat (<constant>)` is a canonical unroll with the trip count written out
// in the source: n copies of the body, wrapped in one `ls` so the loop occupies
// exactly one statement slot in its parent (same arity rule as the `for`
// unroller -- spliced in bare, `#1 repeat (3) s` would give `( delay e s s s )`,
// which does not parse). An elaboration-time constant expression counts too:
// 12.7.2 evaluates the count once, before the loop starts.
// assert: ( delay 32'sb1 ( ls ( := top.c ( + top.c 32'sb1 ) ) ( := top.c ( + top.c 32'sb1 ) ) ( := top.c ( + top.c 32'sb1 ) ) ) )
// assert: ( if ( == top.a 1'b1 ) ( ls ( := top.c ( + top.c 32'sb10 ) ) ( := top.c ( + top.c 32'sb10 ) ) ) )
module top;
  parameter P = 1;
  reg [3:0] c;
  reg a;
  initial begin
    c = 0;
    a = 1'b0;
    #1 repeat (3) c = c + 1;
    if (a == 1'b1) repeat (P + 1) c = c + 2;
  end
endmodule
