// expect: driven by more than one block
// A concatenation target drives several nets from one block, so there is no
// single lhs name to rename into a driver ghost. The block is left
// unrenameable and any conflict it takes part in stays the old refusal.
module top;
  reg a, b;
  wire w, x;
  assign {x, w} = {a, b};
  assign w = b;
  initial begin a = 1'b0; b = 1'b1; end
endmodule
