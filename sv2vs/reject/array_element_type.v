// expect: unpacked array of 'real'
// The refusal names the element type rather than printing slang's
// `FixedSizeUnpackedArrayType` enum (the contract: every refusal prints a
// human reason). Reals are out of subset whatever their arrangement; what
// this pins is that the *message* says so.
module top;
  real r [3:0][1:0];
endmodule
