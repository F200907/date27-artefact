// `wor`, the third kind the head can name. `tri`, `triand` and `trior` are
// the same three tables under other names and stay refused (scope, not
// semantics); the pulled and constant kinds are not resolutions at all.
// assert: ( assign top.w ( resolve wor top.w._d0 top.w._d1 top.w._d2 ) )
module top;
  reg a, b, c;
  wor w;
  assign w = a;
  assign w = b;
  assign w = c;
  initial begin a = 1'b0; b = 1'b1; c = 1'b0; end
endmodule
