// function inlining: static state, automatic reset, nested calls,
// continuous assign with a call becoming an always_comb block
module top;
  reg clk;
  reg [7:0] a, y;
  wire [7:0] w;

  function [7:0] counter(input [7:0] inc);
    reg [7:0] count;    // static: persists between calls
    begin
      count = count + inc;
      counter = count;
    end
  endfunction

  function automatic [7:0] add1(input [7:0] v);
    add1 = v + 8'b1;
  endfunction

  assign w = add1(a);

  always @(posedge clk) begin
    y <= add1(counter(8'b1));
  end
endmodule
