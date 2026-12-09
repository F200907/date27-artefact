// expect: type 'real' has no IR representation
// The IR's values are four-state bit vectors of a declared width. This is the
// corpus's largest single refusal cause, which only became visible once the
// message stopped printing slang's `FloatingType`.
module top;
  real r;
  initial r = 1.0;
endmodule
