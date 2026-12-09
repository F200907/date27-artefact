// The `**` head end to end, violated half. Twin: power_holds.sv.
//
// The two expectations are swapped, so this fails exactly because the width
// rule is real: the self-determined `{ a ** b }` is *not* the same value as
// the context-widened `a ** b`. A lowering that gave both the same width
// would make this pair agree, and the counterexample is what shows it does
// not.
module top;
  logic [3:0] a, b;
  logic [15:0] wide, narrow;
  initial begin
    a = 4'd15;
    b = 4'd10;
    wide = a ** b;
    narrow = { a ** b };
    assert (wide === 16'h0001 && narrow === 16'hac61);
  end
endmodule
