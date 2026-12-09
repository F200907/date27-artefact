// Run-time index into a *scalarized* memory, holding half. Unlike
// `dynsel_holds.sv`'s packed `logic [3:0][3:0]`, an unpacked `mem [0:3]` has
// no single name: the four entries are four IR variables, and the read is a
// guarded mux tree on the bits of the address. The write is still one guarded
// assignment per entry, so this pair also pins that the two halves agree about
// which entry an address names — the tree's leaf order against the write
// chain's `== addr k`.
// `addr` is a port so it is free every transition; the NBA queues 4'd6 into
// whichever entry it names, so `q` ranges over exactly {x, 6}.
// Twin: memsel_violated.sv (same design, `4'd7` -> `4'd6`, the value reached).
module top(input logic clk, input logic [1:0] addr);
  logic [3:0] mem [0:3];
  logic [3:0] q;
  always @(posedge clk) begin
    mem[addr] <= 4'd6;
    q <= mem[addr];
    assert (q !== 4'd7);
  end
endmodule
