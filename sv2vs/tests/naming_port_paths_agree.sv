// A permanent guard on the two ways of
// spelling a reference to one port -- plain (`x`, inside the child) and
// hierarchical (`u.x`, outside it) -- must produce the same name for the same
// wire. These were once two re-derivations of one fact, and the failure
// mode the naming contract warns about is exactly the two drifting apart.
// assert: := top.u.p ( select 32'sb1 32'sb1 top.s )
// assert: := top.q ( select 32'sb1 32'sb1 top.s )
// deny: top.u.x
module child(input wire x);
  reg p;
  always @(x) p = x;
endmodule
module top;
  reg [1:0] s;
  reg q;
  child u(.x(s[1]));
  initial begin
    s = 2'b10;
    q = u.x;
  end
endmodule
