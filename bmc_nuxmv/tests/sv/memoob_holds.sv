// Out-of-range read of a scalarized memory, holding half. The
// conditional chain the read used to be fell through to a literal x when no
// element matched; the mux tree branches on index bits and has no such tail,
// so the rule is carried instead by the range guard around it. This pair is
// what pins that the two agree.
// The index is a counter, not a port, so it is known from sigma_0 on: a free
// input starts x, and an x index reads all-x whether or not it is in range,
// which would make both halves fail for the wrong reason. Two bits wrap
// through 0..3 and never leave the array.
// Twin: memoob_violated.sv, whose only difference is the index's width.
module top(input logic clk);
  logic [3:0] mem [0:3] = '{4'd6, 4'd6, 4'd6, 4'd6};
  logic [1:0] a = 3;
  logic [3:0] q = 4'd6;
  always @(posedge clk) begin
    q <= mem[a];
    a <= a + 1;
    assert (q === 4'd6);
  end
endmodule
