// The ( init <var> <value> ) trailer -- the paper's sigma_0(v) = e
// for a declaration initializer. LRM 10.5 puts a static variable's declaration
// assignment before any initial or always procedure starts, which is exactly
// an initial-state pin; sv2vs used to drop it, so the variable silently
// started at x and the BMC verified the wrong initial state.
//   init:    top.a (scalar), top.v (packed vector), top.p (folded from a
//            parameter expression, so the trailer never carries an operator),
//            top.u (x is a value like any other)
//   no init: top.n, which has no initializer at all
// Every init'd name also appears in ( declared ): the two must stay in sync or
// the encoder pins a variable the design does not have.
module top;
  parameter P = 3;
  logic       a = 1'b1;
  logic [3:0] v = 4'd5;
  logic [7:0] p = P + 1;
  logic       u = 1'bx;
  logic       n;
  initial n = a & v[0] & p[0] & u;
endmodule
