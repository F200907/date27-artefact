// `case` has no IR form; it is lowered to an if-chain over === compares.
// deny: case
// assert: ===
module top;
  reg [1:0] x, y;
  initial begin
    x = 2'b01;
    case (x)
      2'b00: y = 2'b11;
      2'b01: y = 2'b10;
      default: y = 2'b00;
    endcase
  end
endmodule
