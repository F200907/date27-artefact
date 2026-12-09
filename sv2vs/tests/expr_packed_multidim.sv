// A packed value is one contiguous bit vector, so a packed multi-dimensional
// array is flattened: `( declared v[N] )` counts its storage (16 bits, not the
// outer range's four elements) and every select on the outer dimension is
// scaled from element indices to the bit positions those elements occupy.
// Declaring the range width instead put an 8-bit value into 2 bits of a
// 4-bit-wide variable.
// assert: ( declared top.v[16] top.w[16] top.n[16] top.a[8] top.b[4] top.c[4] )
// deny: top.v[4]
// v[1:0] and v[1 +: 2] are elements 1 and 0, i.e. bits 7:0
// assert: ( := top.a ( select 32'sb111 32'sb0 top.v ) )
// assert: ( := top.b ( select 32'sb1011 32'sb1000 top.v ) )
// deny: ( select 32'sb1 32'sb0 top.v )
// v itself is the whole 16 bits, which is why flattening rather than
// scalarizing: there is no IR name for the concatenation of v.0 .. v.3
// assert: ( := top.v 16'b100001100100001 )
// An ascending outer range puts element 0 at the *top* of the storage, so the
// index is translated before it is scaled -- w[0] is bits 15:12.
// assert: ( := top.c ( select 32'sb1111 32'sb1100 top.w ) )
// The driver analysis counts the same bits, so two writes to disjoint elements
// of one net are not a multi-driver conflict (this is br_gh497a's shape).
// assert: ( assign ( select 32'sb111 32'sb0 top.n ) 8'b100001 )
// assert: ( assign ( select 32'sb1111 32'sb1000 top.n ) 8'b1000011 )
module top;
  reg [3:0][3:0] v;
  reg [0:3][3:0] w;
  wire [3:0][3:0] n;
  reg [7:0] a;
  reg [3:0] b, c;
  assign n[1:0] = 8'h21;
  assign n[3:2] = 8'h43;
  initial begin
    v = 16'h4321;
    a = v[1:0];
    b = v[2];
    c = w[0];
  end
endmodule
