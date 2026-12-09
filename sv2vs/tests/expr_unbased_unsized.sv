// '0 '1 'x 'z take the width of their context (LRM 1800-2023 5.7.1) and
// replicate the bit across all of it: '1 into a 4-bit target is 4'b1111, not
// 1'b1 zero-extended. The three targets are the widths that tell those two
// readings apart.
// assert: ( := top.one_b 1'b1 )
// assert: ( := top.four_b 4'b1111 )
// assert: ( := top.wide_b 32'b11111111111111111111111111111111 )
// assert: ( := top.four_b 4'b0 )
// assert: ( := top.four_b 4'bxxxx )
// assert: ( := top.four_b 4'bzzzz )
// deny: top.four_b 4'b1 )
// deny: 4'b0001
module top;
  reg one_b;
  reg [3:0] four_b;
  reg [31:0] wide_b;
  initial begin
    one_b  = '1;
    four_b = '1;
    wide_b = '1;
    four_b = '0;
    four_b = 'x;
    four_b = 'z;
  end
endmodule
