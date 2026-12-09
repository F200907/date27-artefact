// LRM 13.3: a non-ANSI subroutine port and a separate data declaration of the
// same name are one object, which slang merges into the formal while leaving
// the variable in the member list. Collecting both would declare one flat name
// twice -- structurally invalid IR, and the shape of testcases/task_nonansi_*.
// assert: ( declared test.t.x[8] )
// deny: test.t.x[8] test.t.x[8]
module test;
  task t;
    input [7:0] x;
    reg [7:0] x;
    if (x == 8'd10) $display("PASSED");
  endtask
  initial t(8'd10);
endmodule
