// flags: --simulator-order
// #32 S6: a call to an *automatic* user function costs one position per
// formal binding and one per automatic-local/return-variable reset
// (StatementVisitor::expandCall), on top of the inlined body and the
// enclosing statement. A `static` (the SV default inside a module) function
// skips the reset step entirely -- this test deliberately declares `f`
// `automatic` to exercise it; see func_inline_balanced.sv / func_call_in_
// condition.sv for the (non-atomic) hoisting shape itself.
//
// Hand derivation, in emission order:
//   ( := top.f.a 8'b1 )                bind formal a           -> 1
//   ( := top.f.f  x )                  reset return var f      -> 1
//   ( := top.f.tmp x )                 reset local tmp         -> 1
//   ( ls ( noop )                      tmp's own decl, no init -> 1
//        ( := top.f.tmp top.f.a )      body: tmp = a           -> 1
//        ( := top.f.f top.f.tmp ) )    body: f = tmp           -> 1
//   ( := top.y top.f.f )               the enclosing statement -> 1
//   total                                                       = 7
// assert: ( atomic 0 1 2 3 4 5 6 7 )
module top;
  reg [7:0] y;
  function automatic [7:0] f(input [7:0] a);
    reg [7:0] tmp;
    tmp = a;
    f = tmp;
  endfunction
  initial y = f(8'd1);
endmodule
