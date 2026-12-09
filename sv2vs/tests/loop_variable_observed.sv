// `unary_and.v`'s shape, and the refused one: `i` is real state — an
// always block triggers on it and a statement after the loop reads the value
// the loop exited with. sv2vs emits the writes the fold replaces, so both are
// faithful: `i` steps 0, 1, 2 through the bodies and lands on 3, which is what
// `for (i = 0; i < 3; i = i + 1)` leaves behind.
// assert: ( ls ( := top.i 4'b0 ) ( := top.seen 4'b0 ) ( := top.i 4'b1 ) ( := top.seen 4'b1 ) ( := top.i 4'b10 ) ( := top.seen 4'b10 ) ( := top.i 4'b11 ) )
// assert: ( := top.last top.i )
// assert: ( event ( top.i ) ( := top.parity ( u^ top.i ) ) )
module top;
  reg [3:0] i;
  reg [3:0] seen;
  reg [3:0] last;
  reg       parity;
  initial begin
    for (i = 0; i < 3; i = i + 1) seen = i;
    last = i;
  end
  always @(i) parity = ^i;
endmodule
