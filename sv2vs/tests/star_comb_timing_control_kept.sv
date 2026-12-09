// flags: --star-is-comb
// LRM 9.2.2.2.2 -- statements in an always_comb "shall not include those
// that block, have blocking timing or event controls". Converting this one
// would manufacture an illegal always_comb, so the flag declines and the block
// keeps its event control. pr2470181a.v in the Lööw corpus is exactly this
// shape, and its verdict must not move when the flag is on.
// assert: ( always ( event ( top.a ) ( ls ( := top.c 1'b0 ) ( delay
// deny: always_comb
module top;
  logic a, c;
  assign a = 1'b1;
  always @* begin c = 1'b0; #2; c = a; end
endmodule
