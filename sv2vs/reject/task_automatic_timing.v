// expect: timing control in an automatic task
// Inlining gives every call site one shared module-level frame, which is what
// a *static* task has anyway. An automatic task gets a fresh frame per
// invocation, and two invocations overlap exactly when the body can block --
// here both `always` blocks sit inside `slow` at once, each seeing the other's
// `x`.
module top;
  reg [3:0] v, a, b;
  task automatic slow(input [3:0] x);
    #2 v = x;
  endtask
  always @(a) slow(a);
  always @(b) slow(b);
endmodule
