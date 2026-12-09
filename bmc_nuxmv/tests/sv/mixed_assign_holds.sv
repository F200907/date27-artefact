// Mixed blocking/non-blocking in one block, holding half.
// `a` is blocking-assigned 4'd5 before every evaluation of `a + 4'd1`, so the
// only value ever queued into `b` is 6; `b` ranges over exactly {x, 6} and is
// never a known 4'd7. Note this holds *because* the blocking write is visible
// to the following NBA — the invariant is a statement about mixed-assignment
// ordering, not about `b` being untouched.
// Twin: mixed_assign_violated.sv (same design, `4'd7` -> `4'd6`, the value
// that is actually reached).
module top(input logic clk);
  logic [3:0] a, b;
  always @(posedge clk) begin
    a = 4'd5;
    b <= a + 4'd1;
    assert (b !== 4'd7);
  end
endmodule
