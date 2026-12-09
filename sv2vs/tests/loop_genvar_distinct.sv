// The genvar reaches the expression visitor as a per-iteration parameter and
// must fold to a different value in each iteration. Before 2026-07-20 every
// iteration emitted bit 0.
// assert: ( select 32'sb0 32'sb0 top.s
// assert: ( select 32'sb1 32'sb1 top.s
module top;
  reg [1:0] m;
  reg [1:0] s;
  genvar g;
  generate for (g = 0; g < 2; g = g + 1) begin : blk
    always @(s) m[g] = s[g];
  end endgenerate
  initial s = 2'b01;
endmodule
