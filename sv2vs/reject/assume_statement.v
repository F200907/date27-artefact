// expect: assume statement
// An assumption *constrains* the model -- "only consider runs where this
// holds" -- where the IR's one assertion form is an obligation the checker
// must prove. Emitted as `( assert c )` this inverts the direction of the
// claim: a design whose assumption is deliberately restrictive comes back
// VIOLATED with nothing wrong with it. The IR has no `assume` head to lower
// to (bmc_nuxmv/src/grammar.pest), so refusing is the only honest option.
module top;
  reg c;
  initial begin
    c = 1'b0;
    assume (c);
  end
endmodule
