// expect: tri0
// tri0/tri1/trireg/supply* still have no IR form: every one of them
// distinguishes `z` from `x` (that is the whole content of a resistive pull),
// and the paper merges the two. wand/wor are the kinds that survive the merge
// and they are resolved now -- see tests/multidriver_wand.sv.
module top;
  tri0 w;
  reg a, b;
  assign w = a;
  assign w = b;
  initial begin a = 1'b0; b = 1'b1; end
endmodule
