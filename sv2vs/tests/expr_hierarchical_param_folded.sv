// A hierarchical reference to a parameter in a sibling instance must be
// folded to its value, exactly like a plain reference (expr_param_folded.sv)
// -- the parameter has no run-time existence in the IR, so naming it instead
// emits an undeclared name (testcases/pr842.v).
// assert: 32'sb10001
// deny: s.FOO
module sibling;
  parameter FOO = 17;
endmodule
module top;
  reg [7:0] y;
  sibling s();
  initial y = s.FOO;
endmodule
