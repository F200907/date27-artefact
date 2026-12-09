// One added bit is the top bit itself: the replication that spells the fill has
// a single copy in it, so what is left is the `select` alone.
// 8'sb10000001 is -127, which in nine bits is 9'b110000001.
// assert: ( := top.u ( concat ( select 32'sb111 32'sb111 top.s ) top.s ) )
module top;
  reg signed [7:0] s;
  reg [8:0] u;
  initial begin
    s = -127;
    u = s;
    if (u !== 9'b110000001) $display("FAILED"); else $display("PASSED");
  end
endmodule
