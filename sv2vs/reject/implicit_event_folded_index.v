// expect: @(*) read set depends on an unrolled loop variable
// An unrolled loop inside `@(*)`, indexing a scalarized memory. `i` is
// suppressed as a standalone item, but the ?-chain standing in for `m[i]` is
// still emitted over `top.i` — a value the body has folded away, and one a
// block-local loop variable would not even declare. The faithful list is the
// union over iterations, `( top.m.0 top.m.1 )`.
module top;
  reg [3:0] m [0:3];
  reg [3:0] x;
  integer i;
  always @* begin
    for (i = 0; i < 2; i = i + 1) x = m[i];
  end
endmodule
