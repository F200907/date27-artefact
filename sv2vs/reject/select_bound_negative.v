// expect: negative select bound
// A negative bit position is legal Verilog -- `x[-1]` reads x, and a write
// partly below the declared range drops the bits outside it -- but `select`
// bounds are positions in a declared width, so there is no IR that means it.
// Refused rather than emitted as arithmetic (which is what happened while
// constant bounds went unfolded: `( select ( - 32'sb1 ) ... )` passed
// translation and only fell over one tool later).
module top;
  reg [3:0] x;
  reg y;
  initial begin
    x = 4'b0101;
    y = x[-1];
  end
endmodule
