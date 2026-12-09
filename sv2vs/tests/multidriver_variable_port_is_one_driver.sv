// A port whose internal symbol is a *variable* is one driver of the net it
// connects to, and the always blocks writing that variable are not drivers at
// all -- several processes writing one reg is ordinary Verilog. So this net
// has exactly one driver and needs no resolution, however many blocks write
// `o` inside. Invariant 3 has already resolved `o` away, so what those
// blocks write is `top.w` itself.
// assert: ( block 0 ( initial ( := top.w 1'b0 ) ) )
// assert: ( block 1 ( always ( event ( top.w ) ( := top.w 1'b1 ) ) ) )
// deny: top.w._d0
// deny: resolve
module drv(output reg o);
  initial o = 1'b0;
  always @(o) o = 1'b1;
endmodule
module top;
  wire w;
  drv d1(.o(w));
endmodule
