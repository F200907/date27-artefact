// The write side. A run-time bound on the *left* of an assignment goes out
// the same way it does on the right, and the encoder splices through a mask
// instead of a fixed range: 11.5.1 makes a window outside the word write
// nothing and one partly outside write only the bits that are in range.
// (A *net* lvalue takes a constant_select per A.6.1, so this is a procedural
// shape only; addDriver leaves a run-time bound whole-target regardless,
// which can only find a conflict, never miss one.)
// assert: ( := ( select top.i ( + top.i 32'b11 ) top.x ) 4'b1010 )
// The index is a self-determined *read* even here, so it is emitted out of
// the lvalue mode -- a signed one still fills with its own top bit.
// assert: ( := ( select ( + ( concat ( select 32'sb11111 32'sb11111 top.i ) ( select 32'sb11111 32'sb11111 top.i ) ( select 32'sb11111 32'sb11111 top.i ) top.i ) 35'b11111111111111111111111111111111111 ) ( + ( concat
// The scaling multiply reaches an assignment target too.
// assert: ( := ( select ( * ( concat
// The right-hand side is unaffected by the bound's widening.
// deny: ( := ( select top.i ( + top.i 32'b11 ) top.x ) ( concat
module top;
  reg [7:0] x;
  reg [2:1] d;
  reg [3:0][3:0] v;
  integer i;
  initial begin
    i = 2;
    x[i +: 4] = 4'b1010;
    v[i] = 4'b0110;
    d[i] = 1'b1;
  end
endmodule
