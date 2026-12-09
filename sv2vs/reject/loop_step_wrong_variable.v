// expect: loop step does not name the loop variable
// This loop does not terminate: `i` is initialized and tested but never
// stepped, so `i < 3` holds forever. The three legs of a `for` header are
// parsed independently, so it used to unroll to exactly three iterations of a
// loop that runs forever, with `i` and `k` never assigned at all.
module top;
  reg [7:0] acc;
  integer i;
  integer k;
  initial begin
    acc = 8'd0;
    k = 0;
    for (i = 0; i < 3; k = k + 1) acc = acc + 8'd1;
  end
endmodule
