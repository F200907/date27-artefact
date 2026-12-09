// Blocking-assignment (`:=`) path, violated half.
// Twin: blocking_holds.sv (same design, assertion negated).
module top;
  logic x;
  initial begin
    x = 1'b1;
    assert (x === 1'b0);
  end
endmodule
