// Every literal is binary, because the grammar's `value` rule only
// accepts 'b. A decimal or hex literal in the output is unparseable IR.
// assert: 4'b1010
// deny: 'd
// deny: 'h
module top;
  reg [3:0] y;
  initial begin y = 4'd10; y = 4'ha; end
endmodule
