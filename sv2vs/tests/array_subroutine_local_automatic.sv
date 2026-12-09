// An `automatic` frame x-resets everything not copied in, and a
// scalarized array is one reset per element -- over the same odometer the
// declaration was named with, so the two cannot come out in different orders.
// assert: ( := top.pick.tmp.0 8'bxxxxxxxx ) ( := top.pick.tmp.1 8'bxxxxxxxx )
// assert: ( := top.pick.tmp.0 top.pick.v )
module top;
  function automatic [7:0] pick(input [7:0] v);
    reg [7:0] tmp [0:1];
    begin tmp[0] = v; pick = tmp[0]; end
  endfunction
  reg [7:0] r;
  initial r = pick(8'd1);
endmodule
