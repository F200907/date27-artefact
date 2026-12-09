// Only VariableSymbols reach the trailer, so every `wire` is
// referenced by a block and declared nowhere. 299 of the corpus's undeclared
// -name lint errors are this one bug.
// assert: top.w[
module top;
  wire w; reg a;
  assign w = a;
  initial a = 1'b1;
endmodule
