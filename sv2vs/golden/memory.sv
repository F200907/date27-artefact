// scalarized unpacked array: constant and dynamic reads/writes
module top;
  reg [7:0] mem [3:0];
  reg [1:0] idx;
  reg [7:0] r;
  initial begin
    mem[0] = 8'h5a;
    mem[idx] = 8'b1;
    r = mem[3];
    r = mem[idx];
  end
endmodule
