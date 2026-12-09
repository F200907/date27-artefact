// expect: declaration assignment on a connected port's net
// The net form of the same gap. `wire out1 = ident1;` on a connected output
// port is an implicit continuous assign (LRM 10.5) whose lhs is the *parent's*
// connection expression, which no trailer can name -- so it used to be dropped
// with the port, leaving `main.out` undriven and x for ever. That is worse than
// the variable form: the design self-checks with `!=`, x-propagation makes the
// comparison unknown, the FAILED branch is not taken, and the file reports a
// false PASS. testcases/module3.12A.v and testcases/module3.12B.v are the two
// corpus files that agreed with the simulator for exactly that reason.
module mod4 (ident1, out1);
  input [31:0] ident1;
  output [31:0] out1;
  wire [31:0] out1 = ident1;
endmodule

module main;
  wire [31:0] out;
  reg [31:0] val;
  mod4 inst1 (val, out);
  initial begin
    val = 32'h11223344;
    #1 if (out != 32'h11223344) $display("FAILED");
    $display("PASSED");
  end
endmodule
