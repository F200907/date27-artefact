// expect: assertion action block
// The pass/fail action is a whole Statement, not just a $display: this one
// leaves flag at 1 in every simulator and at 0 in IR that dropped it, with
// nothing on stderr. `assert (c) A; else B;` and `assert (c);` used to
// produce byte-identical output.
module top;
  reg c, flag;
  initial begin
    c = 1'b1;
    flag = 1'b0;
    assert (c) flag = 1'b1;
  end
endmodule
