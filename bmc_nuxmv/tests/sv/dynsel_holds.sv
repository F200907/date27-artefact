// Run-time select bound, holding half — the memory-shaped design.
// `mem` is a four-entry packed array, written and read back at an address the
// model checker chooses; `addr` is a port so it is free every transition, and
// with the array flattened to 16 bits both `mem[addr]` are the multiply-scaled
// position the IR carries. The NBA queues 4'd6 into whichever
// entry `addr` names, so `q` ranges over exactly {x, 6} — never a known 4'd7,
// whichever entry that is.
// Twin: dynsel_violated.sv (same design, `4'd7` -> `4'd6`, the value reached).
module top(input logic clk, input logic [1:0] addr);
  logic [3:0][3:0] mem;
  logic [3:0] q;
  always @(posedge clk) begin
    mem[addr] <= 4'd6;
    q <= mem[addr];
    assert (q !== 4'd7);
  end
endmodule
