// expect: ref task argument
// A `ref` formal is an alias for the actual, not a copy: the body's writes are
// visible to the caller as they happen. Inlining gives the task its own frame
// with copy-in/copy-out at the ends, which is a different thing whenever the
// caller can observe the variable mid-task.
module top;
  reg [3:0] v;
  task automatic byref(ref reg [3:0] x);
    x = 4'd1;
  endtask
  initial byref(v);
endmodule
