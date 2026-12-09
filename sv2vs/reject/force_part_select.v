// expect: lvalue of force/release must be a net
// slang answers a `force` of a variable's part-select with a *warning* and an
// InvalidStatement -- no kind, no source range -- so nothing sv2vs's error
// gate stops on. The refusal quotes that warning and takes its location; the
// alternative was `Invalid (#0:0)`, which named neither the construct nor the
// place.
module top;
  reg [3:0] v;
  reg [3:0] in;
  initial begin
    v = 4'b0;
    in = 4'b1010;
    force v[3:2] = in[1:0];
  end
endmodule
