// timing forms: delay, single event, event list, implicit event,
// block-local declaration with initializer
module top;
  reg clk, a, b;
  reg q;
  initial begin : blk
    reg local_r = 1'b1;
    clk = local_r;
    #5 clk = 1'b0;
  end
  always @(posedge clk, negedge a) q <= a;
  always @(*) b = a & q;
endmodule
