// A continuous assign whose RHS calls a function becomes an always_comb block
// (the assign form has nowhere to hoist the call expansions), and its `( := )`
// target is still a driver: renaming reaches inside the promoted body.
// assert: ( := top.w._d0 top.f.f )
// assert: ( assign top.w ( resolve wire top.w._d0 top.w._d1 ) )
module top;
  reg a, b;
  wire w;
  function f(input x);
    f = ~x;
  endfunction
  assign w = f(a);
  assign w = b;
  initial begin a = 1'b0; b = 1'b1; end
endmodule
