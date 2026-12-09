// expect: select on a whole dimension of an unpacked array
// Scalarization names elements, not rows: `m[0]` of a 2-D array denotes three
// IR variables at once, and there is no name -- nor any `select`, which
// counts bit positions in one declared width -- that means them together.
// Refused rather than expanded, because the shapes that would want it
// (whole-row copy, a row passed as an argument) each need their own lowering.
module top;
  reg [7:0] m [0:1][0:2];
  reg [7:0] row [0:2];
  initial row = m[0];
endmodule
