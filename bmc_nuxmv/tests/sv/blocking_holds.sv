// Blocking-assignment (`:=`) path, holding half.
// Twin: blocking_violated.sv (same design, assertion negated).
module top;
  logic x;
  initial begin
    x = 1'b1;
    assert (x === 1'b1);
  end
endmodule
