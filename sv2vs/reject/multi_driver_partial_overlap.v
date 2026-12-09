// expect: overlapping but unequal driver ranges
// Resolution groups drivers by identical range, so two drivers that overlap
// without coinciding have no group to join: bits 1:0 have two drivers and
// bits 3:2 one, which is a genuinely per-bit resolution the word-level form
// cannot express. Refused rather than widened to the union, which would
// invent a driver for bits nobody drives twice.
module top;
  reg [3:0] a;
  reg [1:0] b;
  wire [3:0] w;
  assign w[3:0] = a;
  assign w[1:0] = b;
  initial begin a = 4'b0011; b = 2'b01; end
endmodule
