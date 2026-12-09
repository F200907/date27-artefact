// The `**` head end to end, holding half. Twin: power_violated.sv.
//
// The two right-hand sides are the *same* expression and have different
// answers, which is the whole content of LRM 1800-2023 11.4.10: the exponent
// is self-determined, so `a ** b` takes its **left** operand's width. Under
// the 16-bit assignment the base is widened first and 15**10 comes out
// 0xac61; inside the concatenation it stays 4 bits and comes out 1. An
// encoder that computed wide and truncated once would answer 0xac61 twice.
module top;
  logic [3:0] a, b;
  logic [15:0] wide, narrow;
  initial begin
    a = 4'd15;
    b = 4'd10;
    wide = a ** b;
    narrow = { a ** b };
    assert (wide === 16'hac61 && narrow === 16'h0001);
  end
endmodule
