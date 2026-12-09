// casez does not treat x as a don't-care -- only z (spelled `?` or `z`) is
// masked out. The x bit must survive into MASKED unchanged; === then
// compares both rails, so an x there correctly matches an unknown selector
// bit at that position.
// assert: ( === ( & top.x 2'b10 ) 2'bx0 )
module top;
  reg [1:0] x, y;
  initial begin
    x = 2'b00;
    casez (x)
      2'bx?: y = 2'b01;
      default: y = 2'b00;
    endcase
  end
endmodule
