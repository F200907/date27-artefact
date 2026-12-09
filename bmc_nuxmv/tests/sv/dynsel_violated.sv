// Run-time select bound, violated half — the memory-shaped design.
// `mem` is a four-entry packed array, written and read back at an address the
// model checker chooses; `addr` is a port so it is free every transition, and
// with the array flattened to 16 bits both selects are the multiply-scaled
// position the IR carries. Needs *two* posedges: on the first `q`
// is still x while the NBAs queue, and only once those updates have committed
// can the second edge read 4'd6 back through the same run-time bound and fail.
// Falsifying it also pins the *address*: the write and the read have to land
// on the same entry, which is the whole content of the lowering.
// Twin: dynsel_holds.sv (same design, assertion negated).
module top(input logic clk, input logic [1:0] addr);
  logic [3:0][3:0] mem;
  logic [3:0] q;
  always @(posedge clk) begin
    mem[addr] <= 4'd6;
    q <= mem[addr];
    assert (q !== 4'd6);
  end
endmodule
