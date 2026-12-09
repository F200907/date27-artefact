// addDriver decomposes a net write into the bits it drives, and it read an
// indexed part-select's base and width as a bit range too: `w[3 +: 2]` (bits
// 4:3) and `w[1 +: 2]` (bits 2:1) then overlapped at bit 2 and the pair was
// refused as a multiply-driven net. They are disjoint.
// assert: ( select 32'sb100 32'sb11 top.w )
// assert: ( select 32'sb10 32'sb1 top.w )
module top;
  wire [7:0] w;
  reg [1:0] p, q;
  assign w[3 +: 2] = p;
  assign w[1 +: 2] = q;
endmodule
