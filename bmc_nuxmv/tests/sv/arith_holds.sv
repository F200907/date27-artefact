// Multi-bit word arithmetic + sequenced blocking assignments, holding half.
// Twin: arith_violated.sv (same design, assertion expects the pre-`+` value).
module top;
  logic [3:0] n;
  initial begin
    n = 4'd3;
    n = n + 4'd1;
    assert (n === 4'd4);
  end
endmodule
