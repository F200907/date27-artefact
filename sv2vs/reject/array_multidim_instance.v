// expect: multi-dimensional instance array
// The *naming* generalises exactly as a multi-dimensional unpacked array's
// does (`u.<i>.<j>`, collision-free). The per-element port slicing does not:
// sv2vs leaves it to slang, and for a nested array the connections it
// hands back stride by the outer dimension's count rather than the inner
// one's -- the six elements below reach bit positions 0,1,3,4,6,7 of a
// six-bit wire, overlapping the wrong bits and running two off the end.
// Silently wrong IR, so the shape stays refused.
module leaf(input a); reg r; always @(a) r = a; endmodule
module top;
  wire [5:0] x;
  leaf u [2:0][1:0] (x);
endmodule
