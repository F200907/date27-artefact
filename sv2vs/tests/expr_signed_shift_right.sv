// Was reject/signed_shift_right.v. `>>>` on a signed operand replicates the
// sign bit, which the IR's logical `>>` cannot do -- so it gets its own
// head, `>>s`, rather than a right shift that quietly shifts in zeros.
//
// Unlike the relationals next door this reads only the *left* operand's
// signedness (LRM 11.4.10), the shift amount being self-determined, so it stays
// a separate check in visitBinaryOp. sysfunc_signed_inert.sv holds the
// counterpart: a plain `>>` is logical whatever its operands' signedness, so it
// keeps the unsigned head and drops the casts around it.
// assert: ( >>s top.n 32'sb1 )
module top;
  reg signed [7:0] n;
  reg [7:0] q;
  initial begin
    n = -8;
    q = n >>> 1;
  end
endmodule
