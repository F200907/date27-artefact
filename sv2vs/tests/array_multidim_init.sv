// A nested assignment pattern initializes per element, and the leftmost item
// of each dimension is that dimension's *highest* index -- the reversal is
// per dimension, so a descending outer range and an ascending inner one pull
// in opposite directions in the same declaration.
// assert: ( init top.m.1.0 8'b1 )
// assert: ( init top.m.1.2 8'b11 )
// assert: ( init top.m.0.0 8'b100 )
// assert: ( init top.m.0.2 8'b110 )
module top;
  reg [7:0] m [1:0][0:2] = '{'{8'd1, 8'd2, 8'd3}, '{8'd4, 8'd5, 8'd6}};
endmodule
