// expect: min:typ:max
// Choosing one of the three delays is a tool configuration decision.
module top;
  reg a;
  initial #(1:2:3) a = 1'b0;
endmodule
