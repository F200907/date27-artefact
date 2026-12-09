// expect: array of multi-output gate primitives
// slang reads this as two 3-terminal bufs each driving both net1 and net2;
// the array-of-instances rule makes it two 2-terminal bufs, one per output.
// A single-output gate array is fine -- slang slices those per element.
module top;
  wire net1, net2;
  reg [1:0] d;
  buf ba[1:0] (net1, net2, d);
endmodule
