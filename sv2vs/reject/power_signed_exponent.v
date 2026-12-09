// expect: signed exponent to **
// LRM 1800-2023 11.4.10, Table 11-4: a *negative* exponent has its own
// answers -- 0 for every base except +-1, and x for a base of 0 -- and the
// `**` head says none of that. The exponent is self-determined, so its
// signedness is its own and the IR's unsigned words cannot carry it: reading a
// negative exponent's bits as a large positive number would square-and-
// multiply its way to a confident wrong answer. Refused, as the corpus's own
// `pow-proc.v` and `pow_signed.v` are.
//
// The exemption is a *constant* exponent whose sign bit is clear (`power_
// signed_constant_exponent.sv`): a known non-negative value has nothing for
// the sign to change.
module top;
  reg signed [7:0] base = -2;
  reg signed [7:0] exp = -1;
  reg signed [7:0] res;
  initial begin
    res = base ** exp;
    if (res !== 0) $display("FAILED"); else $display("PASSED");
  end
endmodule
