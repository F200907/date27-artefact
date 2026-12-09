// Non-blocking (`<=`) path, violated half.
// Needs *two* posedges: on the first, `q` is still x and `q !== 1'b1` holds
// while the NBA queues 1; only after that update commits does the second edge
// read back `q === 1'b1` and fail.
// Twin: nba_holds.sv (same design, assertion negated).
module top(input logic clk);
  logic q;
  always_ff @(posedge clk) begin
    q <= 1'b1;
    assert (q !== 1'b1);
  end
endmodule
