// The counterweight to expr_literal_negative_operand.sv: the refusal is
// about the *spelling* slang produces, not about signedness. A signed literal
// whose sign bit is clear, and an unsigned literal with every bit set, both
// still translate -- slang prints them without a leading sign, so the grammar's
// `value` accepts them. The signed one loses its leading zero (`8'sb1111111`,
// seven digits at width 8); that is the grammar's own spelling, not a defect.
// assert: 8'sb1111111
// assert: 8'b11111111
// deny: -8
module top;
  reg [7:0] a;
  reg c, d;
  initial begin
    a = 8'b00001111;
    c = (a === 8'sb01111111);
    d = (a === 8'b11111111);
  end
endmodule
