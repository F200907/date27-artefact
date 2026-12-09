// The always_comb is at the *lowest* label, so source order alone
// fires it first -- exactly what LRM 9.2.2.2 forbids ("triggered once at time
// zero, after all initial and always procedures have been started").
//
// This is also the shape that deadlocks a naive composition of --comb-last
// with --deterministic: source order holds the initial while the always_comb
// is ready, and the start gate holds the always_comb until the initial has started.
// `emit_priority_order`'s grouping is what keeps a successor available, and
// the assertion being *reached* is what proves it -- a deadlocked model would
// come back HOLDS/vacuous instead.
module top;
  logic a, y;
  always_comb y = a;
  initial begin
    a = 1'b1;
    #1;
    if (y !== 1'b1) $display("FAILED: always_comb did not settle, y=%b", y);
    else            $display("PASSED");
  end
endmodule
