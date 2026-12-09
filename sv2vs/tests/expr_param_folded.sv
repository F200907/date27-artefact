// Parameters are elaboration-time constants and must be folded to their VALUE.
// Emitting the name instead gives the BMC a free variable that appears in no
// trailer -- which is what happened before 2026-07-20.
// deny: top.W
module top;
  parameter W = 3;
  reg [7:0] y;
  initial y = W;
endmodule
