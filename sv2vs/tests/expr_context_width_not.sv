// `~` is the bitwise operator the width *does* reach: its operand is widened to
// the context (LRM 11.6.1) and the complement turns the extension's zeros into
// ones, so `~a` is 32'hffffff00 here and not 32'h000000ff. `& | ^` are exempt
// -- zero-extending both operands and truncating the result leaves every bit
// alone -- so they keep their operands as written, and `~` and `~^` get the
// extension spelled out.
// This is `testcases/br_gh37.v`'s shape (`~a >>> 5` under a wider context), the
// second of the two corpus files loow-replication measured returning the wrong
// verdict; the right shift there is harmless on its own, the `~` under it is
// not.
// assert: ( := t.foo ( ~ ( concat 24'b000000000000000000000000 t.a ) ) )
module t;
  reg [31:0] foo;
  reg [7:0] a;
  initial begin
    a = 8'hff;
    foo = ~a;
    if (foo !== 32'hffffff00) $display("FAILED"); else $display("PASSED");
  end
endmodule
