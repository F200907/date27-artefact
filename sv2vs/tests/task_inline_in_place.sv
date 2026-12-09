// A task call is a *statement*, so its expansion is spliced where the call
// stands. A function's expansion may be hoisted before the enclosing statement
// because a function body cannot carry a timing control; a task body can, and
// hoisting a `( delay … )` out of position would change the schedule.
// Both `( delay )` forms must stay inside the second `if` arm here, after the
// unconditional first one.
// assert: ( if top.go ( ls ( := top.step.d 32'sb1 ) ( delay top.step.d
// deny: ( ls ( := top.step.d 32'sb1 ) ( delay top.step.d ( := top.v 1'b1 ) ) ( noop ) ( if
module top;
  reg go, v;
  task step(input integer d);
    #d v = 1'b1;
  endtask
  initial begin
    if (go) step(1);
  end
endmodule
