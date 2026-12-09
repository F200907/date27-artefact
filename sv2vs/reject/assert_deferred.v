// expect: deferred assertion
// A deferred assertion (LRM 16.4) is checked in the observed region and is
// cancelled if its block re-executes in the same time step. Under the
// queueless transition a plain `( assert c )` is checked at the micro-step it
// sits in -- exactly the mid-settling reading `#0` is written to avoid -- so
// dropping the `#0` reports a glitch as a violation.
module top;
  reg c;
  initial begin
    c = 1'b0;
    assert #0 (c);
  end
endmodule
