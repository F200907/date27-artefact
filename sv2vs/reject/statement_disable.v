// expect: `disable`
// A non-local jump out of a named block: no IR form, and the flattener's
// positions are a tree with no edge for it.
module top;
  reg a;
  initial begin : blk
    a = 1'b0;
    disable blk;
  end
endmodule
