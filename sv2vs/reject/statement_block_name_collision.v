// expect: is declared more than once
// A *named statement block* is the one source scope that still contributes
// nothing to the flat name (instances and generate blocks have their §27.4
// segments), so two blocks' locals mangle to the same `a.x` and the writes
// through `a.b.x` / `a.c.x` would silently be writes to one variable.
//
// The check that catches it is VerySmol::claimName, reached here through
// declareValue, kept armed for exactly this: a name collision is invisible in
// structurally valid IR. Its instance and subroutine-frame claims are no
// longer reachable from any *same-kind* shape, but stay for the same reason —
// and they share one map, which is what catches the cross-kind case
// in reject/instance_subroutine_name.v.
module a;
  initial begin : b
    reg x;
  end
  initial fork : c
    reg x;
  join

  initial begin
    a.b.x = 1'b0;
    a.c.x = 1'b1;
  end
endmodule
