// A negative signed initializer must lose its sign before it is
// spelled. SVInt prints -2 as `-8'sb10`, and the IR grammar's `value`
// production -- unlike `expr`, which never needs a minus because negation is
// an operator there -- has no place for a leading sign, so the emitted form
// would not parse. Dropping the sign is lossless: the initializer has already
// been converted to the variable's type, so the two's-complement pattern at
// that width is the same value.
// assert: ( init top.n 8'b11111110 )
// deny: -8'sb
module top;
  reg signed [7:0] n = -2;
endmodule
