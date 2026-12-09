// An ignored statement ($display and friends) must emit ( noop ), not the
// empty string: any parent that grammatically requires a statement would
// otherwise be left without one --
//   #1 $display(...);        -> ( delay e )        -- 80x in the corpus
//   if (c) $display(...);    -> ( if e )           -- unparseable either way
// assert: ( delay 32'sb1 ( noop ) )
// assert: ( if ( == top.a 1'b1 ) ( noop ) )
module top;
  reg a;
  initial begin
    a = 1'b0;
    #1 $display("tick");
    if (a == 1'b1) $display("hit");
  end
endmodule
