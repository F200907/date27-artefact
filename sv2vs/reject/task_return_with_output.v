// expect: return inside a task with output arguments
// Inlining does not cut off the statements after a `return` (the accepted gap
// from #4). Without copy-out that leaves a stale value; with it the trailing
// statements run and *then* overwrite the caller's variable, so `v` would come
// out 4'd2 where every simulator gives 4'd1.
module top;
  reg [3:0] v;
  task t(output [3:0] o);
    begin
      o = 4'd1;
      return;
      o = 4'd2;
    end
  endtask
  initial t(v);
endmodule
