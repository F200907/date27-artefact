// expect: loop bound does not name the loop variable
// The bound tests `j`, which the loop never touches, so the trip count is
// whatever `j` happens to hold rather than the three iterations the header
// reads like. `parseStop` looked only at the right operand.
module top;
  reg [7:0] acc;
  integer i;
  integer j;
  initial begin
    acc = 8'd0;
    j = 0;
    for (i = 0; j < 3; i = i + 1) acc = acc + 8'd1;
  end
endmodule
