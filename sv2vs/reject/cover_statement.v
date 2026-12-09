// expect: cover statement
// A cover point asks whether a state is *reachable*, and its failure carries
// no defect claim at all. Emitted as `( assert c )` it becomes a proof
// obligation, so a cover point that is merely hard to reach reads as a bug in
// the design. The IR has no `cover` head to lower to
// (bmc_nuxmv/src/grammar.pest).
module top;
  reg c;
  initial begin
    c = 1'b0;
    cover (c);
  end
endmodule
