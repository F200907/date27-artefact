// The function form of the same shape, and the one that used to be *silently*
// wrong: the reference took the calling scope (`top.f.a`) while the trailer
// declared `top.u.f.a`, and sv2vs still exited 0. Both sides now come from the
// subroutine's own parent chain, so the return variable `<scope>.<fn>.<fn>`
// lands in the declaring instance as well.
// assert: ( := top.u.f.a 8'b11 )
// assert: ( := top.y top.u.f.f )
// assert: top.u.f.a[8]
// assert: top.u.f.f[8]
// deny: top.f.
module top;
  reg [7:0] y;
  helper u();
  initial y = u.f(8'd3);
endmodule
module helper;
  function [7:0] f(input [7:0] a);
    f = a + 8'd1;
  endfunction
endmodule
