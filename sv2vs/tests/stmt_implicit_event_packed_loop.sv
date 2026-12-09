// The shape the folded-loop-variable refusal must *not* catch: a packed select
// is not scalarized, so the collector records the base name and the loop
// variable folds out of both index positions. Nothing in the read set mentions
// `i`, and the one event list is faithful to every unrolling. `d = c` shows
// the list is still a union over the whole controlled statement.
// assert: ( event ( top.a top.c )
// deny: == top.i
module top;
  reg [3:0] a, b;
  reg c, d;
  integer i;
  always @* begin
    for (i = 0; i < 4; i = i + 1) b[i] = a[i];
    d = c;
  end
  initial begin a = 4'b0; c = 1'b0; end
endmodule
