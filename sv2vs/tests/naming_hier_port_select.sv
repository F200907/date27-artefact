// A hierarchical reference to a port whose connection is a *select* has no
// single symbol to redirect to, so a symbol-to-symbol walker refused it.
// Sharing one resolution with the plain-reference path re-emits the
// connection expression structurally instead, in the scope it was written in
// -- three levels deep, and through an instance array's per-element slicing.
// assert: := top.p ( select 32'sb0 32'sb0 top.s )
// assert: := top.q ( select 32'sb1 32'sb1 top.s )
// deny: top.m
module leaf(input wire x, output reg z);
  always @(x) z = ~x;
endmodule
module mid(input wire a, output wire b);
  leaf l(.x(a), .z(b));
endmodule
module top;
  reg  [1:0] s;
  wire [1:0] t;
  reg p, q;
  mid m[1:0] (.a(s), .b(t));
  initial begin
    s = 2'b10;
    p = m[0].l.x;
    q = m[1].a;
  end
endmodule
