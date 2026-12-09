// A step that shifts rather than adds. The header legs are evaluated, not
// pattern-matched into an operator and a constant, so `vect = vect << 1` folds
// exactly as `i = i + 1` does -- and folds it with the source's own width, so
// the shift truncates at 4 bits the way the assignment does. Five corpus files
// (`ga_or`, `ga_nor`, `unary_xor`, `unary_xnor1`, `unary_xnor2`) are refused
// for nothing but this shape.
// assert: ( ls ( := top.vect 4'b1 ) ( := top.m ( | top.m 4'b1 ) ) ( := top.vect 4'b10 ) ( := top.m ( | top.m 4'b10 ) ) ( := top.vect 4'b100 ) ( := top.m ( | top.m 4'b100 ) ) ( := top.vect 4'b1000 ) )
module top;
  reg [3:0] m;
  reg [3:0] vect;
  initial begin
    m = 4'b0;
    for (vect = 4'b0001; vect != 4'b1000; vect = vect << 1) m = m | vect;
  end
endmodule
