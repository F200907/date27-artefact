// expect: string literal
// Refused wherever a value is emitted, not where it is only a `$display`
// banner (see display_banner_conditional.v for that path).
module top;
  reg [8*5:1] s;
  initial s = "hello";
endmodule
