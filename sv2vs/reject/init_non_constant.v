// expect: non-constant declaration initializer
// The paper fixes sigma_0(v) = e only for constant e. A non-constant
// initializer is time-zero *behaviour* -- it runs before any procedure starts
// (LRM 10.5), which the IR has no form for -- so it is refused rather than
// dropped, which is what silently started the variable at x.
module top(input wire c);
  reg r = c;
endmodule
