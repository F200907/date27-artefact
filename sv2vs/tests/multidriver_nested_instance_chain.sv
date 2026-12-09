// Two sibling instances drive one net through two levels of port. Every level
// in between is a net port, which registers nothing of its own, so the two
// `assign`s at the bottom are the only drivers registered and they land on
// `top.Z` -- once each, however deep the chain. Counting the port
// connections instead reached neither of them: the enclosing one saw a net,
// the inner ones saw their parent's port.
// assert: ( assign top.Z._d0 ( ? ( select 32'sb0 32'sb0 top.sel ) ( select 32'sb0 32'sb0 top.A ) 1'bz ) )
// assert: ( assign top.Z._d1 ( ? ( select 32'sb1 32'sb1 top.sel ) ( select 32'sb1 32'sb1 top.A ) 1'bz ) )
// assert: ( assign top.Z ( resolve wire top.Z._d0 top.Z._d1 ) )
module top;
  reg [1:0] sel, A;
  wire Z;
  parent parent(.sel(sel), .A(A), .Z(Z));
endmodule
module parent(input [1:0] sel, input [1:0] A, inout Z);
  child child[1:0](.sel(sel), .A(A), .Z(Z));
endmodule
module child(input sel, input A, inout Z);
  assign Z = sel ? A : 1'bz;
endmodule
