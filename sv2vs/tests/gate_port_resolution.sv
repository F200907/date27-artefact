// A gate inside a child module resolves its terminals through the port
// connections: no `top.u.` name is emitted.
// assert: ( assign top.o ( ~ ( & top.a top.b ) ) )
// deny: top.u.
module leaf(input p, input q, output r);
  nand n (r, p, q);
endmodule
module top(input a, input b, output o);
  leaf u (.p(a), .q(b), .r(o));
endmodule
