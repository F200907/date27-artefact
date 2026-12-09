// flags: --simulator-order
// a design rich enough to show several block kinds with their atomic sets
// (or lack thereof) in one file: an initial, an always_ff, an always_comb,
// and a plain assign that correctly gets no atomic set.
module top;
  reg clk, rst, d, q;
  reg [3:0] cnt;
  wire ndq;

  assign ndq = ~q;

  always_comb d = rst ? 1'b0 : ndq;

  always_ff @(posedge clk) begin
    if (rst) q <= 1'b0;
    else q <= d;
  end

  initial begin
    cnt = 4'd0;
    rst = 1'b1;
    #1 rst = 1'b0;
  end
endmodule
