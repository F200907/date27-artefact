// expect: event control in an initial block
// Event control inside an initial block has no IR form.
module top;
  reg clk, d;
  initial begin
    d = 1'b0;
    @(posedge clk) d = 1'b1;
  end
  always #5 clk = ~clk;
endmodule
