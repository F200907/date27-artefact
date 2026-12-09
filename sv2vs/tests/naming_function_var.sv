// Function locals are module state <scope>.<fn>.<var>,
// and the return value is <scope>.<fn>.<fn>.
// assert: top.f.v
// assert: top.f.f
module top;
  reg [7:0] y;
  function [7:0] f(input [7:0] a);
    reg [7:0] v;
    begin v = a; f = v + 8'd1; end
  endfunction
  initial y = f(8'd3);
endmodule
