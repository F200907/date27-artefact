// A subroutine's frame belongs to the instance that
// *declares* it, so a call from elsewhere still spells `top.u.set.val`. The
// body runs in that instance too, where `out` is a port and resolves one level
// up through its port to the caller's `w` -- not to a `top.u.out` declared nowhere.
// assert: ( := top.u.set.val 1'b1 )
// assert: ( := top.w top.u.set.val )
// assert: top.u.set.val[1]
// deny: top.set.val
// deny: top.u.out
module top;
  wire w;
  jobs u(w);
  initial u.set(1'b1);
endmodule
module jobs(out);
  output out;
  reg out;
  task set(input val);
    out = val;
  endtask
endmodule
