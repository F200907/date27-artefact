// A *net* declaration assignment is an implicit continuous assign
// (LRM 10.5: `wire w = vara & varb;` drives w for all time), not a sigma_0, so
// its *value* must never reach the ( init ) trailer. This is why
// recordInitializer takes a VariableSymbol rather than sitting beside
// declareValue, which both nets and variables go through. `k` is the sharp
// case: its right-hand side folds, so recordInitializer would happily pin it.
// deny: ( init top.k 1'b1 )
// What a net does pin is LRM 6.6's undriven default z — the fact
// the ( declared ) trailer has no room for — and the driver overwrites it.
// assert: ( init top.w 1'bz )
// assert: ( init top.k 1'bz )
// It must not be dropped either — it emits the same block a
// written-out `assign w = ~c;` would, or the net is declared and never driven
// and every property over it is vacuous.
// assert: ( assign top.w ( ~ top.c ) )
// assert: ( assign top.k 1'b1 )
// assert: ( init top.r 1'b1 )
module top(input wire c);
  wire w = ~c;
  wire k = 1'b1;
  reg  r = 1'b1;
endmodule
