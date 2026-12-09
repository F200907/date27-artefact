// expect: repeat count is not a constant integer
// A `repeat` whose count is only known at run time is a backward edge, which
// the IR's statement tree has no form for: the constant-count case unrolls
// because the trip count is in the source, and this one has nothing to unroll
// to. `br967.v`'s `repeat (10.4)` reaches the same refusal from the other side
// -- a constant, but not an integer one.
module top;
  reg [3:0] c;
  reg [2:0] r;
  initial begin
    r = 3;
    repeat (r) c = c + 1;
  end
endmodule
