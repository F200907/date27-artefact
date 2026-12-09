// expect: driven by more than one block
// `tri` is per LRM identical to `wire`, but only `wire`, `wand` and `wor` are
// resolved so far -- so a multiply-driven `tri` keeps the old refusal rather
// than silently taking the wire answer. A single-driver `tri` still translates.
module top;
  reg a, b;
  tri w;
  assign w = a;
  assign w = b;
  initial begin a = 1'b0; b = 1'b1; end
endmodule
