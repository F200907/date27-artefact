// Out-of-range read of a scalarized memory, violated half. Three bits
// of index on a four-entry array: starting at 3 the counter steps to 4 on the
// second edge, and `mem[4]` fails the read's range guard, whose other arm is a
// literal x — so `q === 4'd6` fails even though every entry of the array holds
// 4'd6. Nothing else in the design can produce an x.
// Twin: memoob_holds.sv (`[2:0] a` -> `[1:0] a`, which cannot leave the
// array).
module top(input logic clk);
  logic [3:0] mem [0:3] = '{4'd6, 4'd6, 4'd6, 4'd6};
  logic [2:0] a = 3;
  logic [3:0] q = 4'd6;
  always @(posedge clk) begin
    q <= mem[a];
    a <= a + 1;
    assert (q === 4'd6);
  end
endmodule
