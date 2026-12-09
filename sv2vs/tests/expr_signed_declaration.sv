// A `signed` declaration is not itself refusable.
// The IR records only a width, keeping signedness on
// the operator where LRM 11.8.1 puts it -- so every operator here that treats
// its operands bit-for-bit keeps the unsigned head it always had.
//
// `s >= u` is now the load-bearing case of this file, and it is an
// anti-regression: 11.8.1 makes one unsigned operand enough to turn the whole
// comparison unsigned, so `>=` and not `>=s` is the *correct* head. Getting it
// backwards would be a wrong verdict in the opposite direction to the one the
// signed heads fixed. The both-signed half lives in expr_signed_compare.sv.
// assert: ( := top.c ( === top.s 8'b11111111 ) )
// assert: ( := top.m ( & top.s 8'b1111 ) )
// assert: ( := top.m ( concat ( select 32'sb11 32'sb0 top.s ) 4'b0 ) )
// assert: ( := top.c ( >= top.s top.u ) )
module top;
  reg signed [7:0] s;
  reg [7:0] u, m;
  reg c;
  initial begin
    s = -1;
    u = 8'hff;
    c = (s === 8'hff);
    m = s & 8'h0f;
    m = {s[3:0], 4'b0};
    c = (s >= u);
  end
endmodule
