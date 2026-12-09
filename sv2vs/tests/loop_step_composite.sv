// A step that is a composite constant function of the loop variable. Nothing
// requires the step to mention the variable *once*, or at the top of its
// expression: `a = (a << 1) | 1` is evaluated with `a` bound to the value the
// previous iteration left, so the fold walks 1, 3, 7 and exits at 15. Six
// corpus files (the `ga_and`/`ga_mod`/`ga_nand`/`ga_xor`/`ga_xnor` family)
// write their loop this way.
// assert: ( ls ( := top.a 4'b1 ) ( := top.m ( | top.m 4'b1 ) ) ( := top.a 4'b11 ) ( := top.m ( | top.m 4'b11 ) ) ( := top.a 4'b111 ) ( := top.m ( | top.m 4'b111 ) ) ( := top.a 4'b1111 ) )
module top;
  reg [3:0] m;
  reg [3:0] a;
  initial begin
    m = 4'b0;
    for (a = 4'h1; a != 4'hf; a = (a << 1) | 1) m = m | a;
  end
endmodule
