// task inlining: in-place splice, LRM 13.5.1 copy-in/copy-out, a timing
// control in the body, a task that writes module state directly, and one task
// calling another
module top;
  reg clk;
  reg [7:0] a, b, y;
  reg [7:0] count;

  task tick;            // no arguments, writes module state directly
    count = count + 8'b1;
  endtask

  task scale(input [7:0] v, output [7:0] r);
    begin
      tick;
      r = v + v;
    end
  endtask

  task bump(inout [7:0] v);
    v = v + 8'b1;
  endtask

  task pulse(input [7:0] w);
    #2 y = w;
  endtask

  always @(posedge clk) begin
    scale(a, b);
    bump(a);
  end

  initial begin
    count = 8'b0;
    pulse(8'b1);
  end
endmodule
