// multi-dimensional unpacked arrays: one name per element, `<base>.<i>.<j>`,
// row-major over the declared ranges. `mem` is 2-D with a descending outer
// dimension (so the pattern's leftmost row is index 1) and `cube` is 3-D.
// Covers all four shapes the scalarization has to get right: per-element
// init, a fully constant read/write, a fully dynamic one, and a mixed one
// where only the inner index is dynamic.
module top;
  reg [7:0] mem [1:0][0:2] = '{'{8'd1, 8'd2, 8'd3}, '{8'd4, 8'd5, 8'd6}};
  reg cube [0:1][0:1][0:1];
  reg [1:0] i, j;
  reg [7:0] r;
  initial begin
    mem[0][2] = 8'h5a;
    mem[i][j] = 8'h01;
    mem[1][j] = 8'h02;
    cube[1][0][1] = 1'b1;
    r = mem[1][0];
    r = mem[i][j];
    r = mem[i][2];
  end
endmodule
