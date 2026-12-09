// A net declaration assignment routes through the same emission tail
// as a written-out continuous assign, so it inherits the always_comb promotion
// — the `assign` form has no place for the hoisted call expansions.
// assert: ( always_comb ( ls ( := top.f.x top.a )
// assert: ( := top.w top.f.f )
// deny: ( assign top.w
module top(input wire a);
  function automatic f(input x);
    f = ~x;
  endfunction
  wire w = f(a);
endmodule
