// expect: procedural continuous assignment (`assign`)
// The `assign` spelling of reject/procedural_force.v's refusal.
module top;
  reg a;
  initial begin
    a = 1'b0;
    assign a = 1'b1;
  end
endmodule
