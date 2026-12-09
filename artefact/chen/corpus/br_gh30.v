// Regression test for GitHub issue #30 : failed assertion in eval_tree.cc
module bug();

wire [3:0] y;

assign y = 1 * (1 ? (1.0 * 0) : 1);

initial begin
  #0; // wjp: wait for continuous assign
  if (y === 4'd0)
    $display("PASSED");
  else
    $display("FAILED");
end

endmodule
