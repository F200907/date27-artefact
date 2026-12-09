// The corpus spells its self-check banners in every case ("PASSED",
// "Failed", "failed"), so the PASS/FAIL match has to be case-insensitive,
// not just the all-caps spelling.
// assert: ( assert 0 )
// assert: ( assert 1 )
module top;
  reg a;
  initial begin
    a = 1'b0;
    if (a == 1'b1) $display("passed");
    else $display("Failed: expected 1, got %b", a);
  end
endmodule
