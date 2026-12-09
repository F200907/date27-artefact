// A call inside an if condition must be hoisted BEFORE the if, not emitted
// inside the condition expression (there is no call expression in the IR).
// assert: ( ls ( := top.f.a
// deny: ( if ( == ( call
module top;
  reg [7:0] y;
  function [7:0] f(input [7:0] a);
    f = a;
  endfunction
  initial begin
    if (f(8'd1) == 8'd1) y = 8'd9;
  end
endmodule
