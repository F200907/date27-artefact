// `@(*)` is made explicit by sv2vs: the IR has one event form, and
// the read set is a question about the source. IEEE 1800-2023 9.4.2.2 rules
// exercised here, one per block:
//   1. reads of the right-hand side, not the assignment target
//   2. a name read only in a nested timing control is *not* added (`@(g) …`)
//   3. an index on the left-hand side of an assignment *is* a read
//   4. a call contributes its arguments, not what its body reads — this is the
//      one place `@(*)` differs from `always_comb` (9.2.2.2.2)
// assert: ( event ( top.a top.q ) ( := top.b
// assert: ( event ( top.a ) ( event ( top.g ) ( := top.h top.a
// assert: ( event ( top.i top.a ) ( := ( select top.i top.i top.w ) top.a
// assert: ( event ( top.a ) ( ls ( := top.f.v top.a )
// the target is never a trigger on its own account, and `q`, read only inside
// the function body, must not reach the call site's event list
// deny: ( event ( top.b
// deny: ( event ( top.a top.g
// deny: ( event ( top.a top.q ) ( ls
module top;
  parameter [3:0] P = 2;
  reg a, b, g, h, q;
  reg [3:0] i;
  reg [3:0] w;
  reg [3:0] fout;

  // every addend is written at the sum's own 4 bits: this fixture is about the
  // event list, and a narrower addend would widen under the assignment context
  // and be refused (expr_context_width_add.sv) before the list is ever reached
  function [3:0] f(input v);
    f = {3'b0, v} + {3'b0, q} + P;
  endfunction

  always @(*) b = a & q;
  always @(*) @(g) h = a;
  always @(*) w[i] = a;
  always @(*) fout = f(a);

  initial begin a = 1'b0; g = 1'b0; q = 1'b0; i = 4'b0; end
endmodule
