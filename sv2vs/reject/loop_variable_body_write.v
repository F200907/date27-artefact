// expect: assignment to the loop variable in the loop body
// The body's own write to `i` is folded like every other reference, so it
// emits `( := 32'sb0 ( + 32'sb0 32'sb1 ) )` — an assignment to a literal. The
// emits the header's writes but cannot rescue this one: the write changes the
// trip count, which the unroller computed from the header alone, and the next
// iteration's emitted `( := top.i … )` would overwrite it as if it had never
// happened. Two iterations of this loop run in a simulator, three unroll here.
module top;
  reg [3:0] seen;
  integer i;
  initial for (i = 0; i < 3; i = i + 1) begin
    i = i + 1;
    seen = i[3:0];
  end
endmodule
