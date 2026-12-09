// Multi-bit word arithmetic + sequenced blocking assignments, violated half.
// Asserts the *pre-increment* value, so it fails exactly because the second
// blocking assignment really did evaluate `n + 1` and store 4.
// Twin: arith_holds.sv.
module top;
  logic [3:0] n;
  initial begin
    n = 4'd3;
    n = n + 4'd1;
    assert (n === 4'd3);
  end
endmodule
