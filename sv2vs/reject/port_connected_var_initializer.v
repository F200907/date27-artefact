// expect: declaration initializer on a connected port
// A connected port's internal variable is not declared in its own instance
// (port resolution names it one level up), so `( init … )` has no name to pin the
// declaration initializer on. Dropping it left the parent's net x for ever:
// `main.test` never took 0, so `test !== 0` held and the design's own FAILED
// banner became reachable. testcases/pr872.v and testcases/pr2790236.v are the
// corpus files this came from; the latter also carries the split
// `output a; reg a = 1'b0;` spelling of the same thing.
module foo (output reg bar = 0);
endmodule

module main;
  wire test;
  foo u1 (test);
  initial begin
    #1 if (test !== 0) $display("FAILED");
    $display("PASSED");
  end
endmodule
