// expect: net drive strength
// Drive strengths only matter when they arbitrate between drivers.
module top;
  wire (pull1, strong0) w;
  reg a;
  assign w = a;
  initial a = 1'b0;
endmodule
