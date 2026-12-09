// flags: --simulator-order
// #32 S6: an `initial` block gets an atomic set too (user decision -- a real
// simulator runs an initial block non-preemptively as well; recorded
// unconditionally for every procedural block kind, --simulator-order only
// gates emission). Body is `ls` of two `:=`, so n = 1 + 1 = 2.
// assert: ( atomic 0 1 2 )
module top;
  reg a;
  initial begin
    a = 1'b0;
    a = 1'b1;
  end
endmodule
