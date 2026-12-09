// flags: --simulator-order
// #32 S6, for a task: on top of what a function call costs (one position per
// copied-in formal, one per automatic local reset), a task pays one more per
// *output* formal at each end — the reset it needs because nothing is copied
// in, and the LRM 13.5.1 copy-out after the body.
//
// Hand derivation, in emission order:
//   ( := top.t.v top.a )               copy in formal v        -> 1
//   ( := top.t.r x )                   reset formal r (output) -> 1
//   ( := top.t.tmp x )                 reset local tmp         -> 1
//   ( ls ( noop )                      tmp's own decl, no init -> 1
//        ( := top.t.tmp top.t.v )      body: tmp = v           -> 1
//        ( := top.t.r top.t.tmp ) )    body: r = tmp           -> 1
//   ( := top.y top.t.r )               copy out formal r       -> 1
//   ( noop )                           the call statement      -> 1
//   total                                                       = 8
// assert: ( atomic 0 1 2 3 4 5 6 7 8 )
module top;
  reg [7:0] a, y;
  task automatic t(input [7:0] v, output [7:0] r);
    reg [7:0] tmp;
    tmp = v;
    r = tmp;
  endtask
  initial t(a, y);
endmodule
