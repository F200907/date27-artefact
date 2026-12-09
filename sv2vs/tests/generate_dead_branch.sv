// Only the instantiated branch of a `generate if` may be translated. The dead
// branch used to be emitted too, which made real designs look multi-driven.
// assert: := top.y 1'b1
// deny: 1'b0
module top;
  reg y;
  generate if (1) begin : taken
    always @(*) y = 1'b1;
  end else begin : dead
    always @(*) y = 1'b0;
  end endgenerate
endmodule
