// Perturbation twin of loop_runtime_holds.sv: the same loop, one more expected
// iteration. Falsifying it needs the guards to have fired exactly three times,
// so the counterexample is evidence that the unrolling ran the loop rather
// than that the assertion was unreachable.
module top;
  reg [7:0] n = 8'd3;
  reg [7:0] count;
  reg [7:0] i;
  initial begin
    count = 8'd0;
    for (i = 8'd0; i < n; i = i + 8'd1) count = count + 8'd1;
    assert (count == 8'd4);
  end
endmodule
