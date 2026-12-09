// The other connection shape with no symbol of its own: a concatenation.
// Same story as naming_hier_port_select.sv -- the hierarchical reference
// re-emits the connection expression rather than following it symbol to
// symbol, so `u.x` reads the two wires the concat names.
// assert: := top.q ( concat top.a top.b )
// deny: top.u.x
module leaf(input wire [1:0] x);
  reg [1:0] y;
  always @(x) y = x;
endmodule
module top;
  reg a, b;
  reg [1:0] q;
  leaf u({a, b});
  initial begin
    a = 1'b1;
    q = u.x;
  end
endmodule
