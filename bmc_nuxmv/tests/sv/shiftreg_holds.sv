// Multi-cycle clocked design (`always_ff` + `<=`), holding half.
// `sr` is one-hot-or-zero for the whole run: it starts at 4'b0001 and each
// posedge shifts it left, so it takes only 1, 2, 4, 8, 0 (and, if a posedge
// beats the `initial` block, values still carrying x, which `!==` treats as
// unequal). 4'd9 = 4'b1001 has two bits set and is therefore unreachable —
// a real invariant of the shift register, not a vacuous one.
// Twin: shiftreg_violated.sv (same design, `4'd9` -> `4'd8`, which *is*
// reached, on the fourth edge).
module top(input logic clk);
  logic [3:0] sr;
  initial sr = 4'b0001;
  always_ff @(posedge clk) begin
    sr <= sr << 1;
    assert (sr !== 4'd9);
  end
endmodule
