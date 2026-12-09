// expect: loop bound does not name the loop variable
// `3 > i` is a legal and terminating loop, refused deliberately: the loop
// variable has to sit on the left of the bound so one check covers both the
// "wrong variable" and the "no variable" cases. Accepting it would mean
// mirroring the comparison, which buys no corpus file.
module top;
  reg [7:0] acc;
  integer i;
  initial begin
    acc = 8'd0;
    for (i = 0; 3 > i; i = i + 1) acc = acc + 8'd1;
  end
endmodule
