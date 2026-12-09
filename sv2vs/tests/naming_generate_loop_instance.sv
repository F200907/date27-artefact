// A module instantiated in a generate loop: the loop iteration contributes
// `<label>.<genvar>` to the flat name (naming contract #1), so each iteration
// names its own copy of the leaf's state instead of collapsing onto top.c.
// Was reject/generate_instance_name.v while this shape was refused.
// assert: ( declared top.w[2] top.g.0.c.r[1] top.g.1.c.r[1] )
// assert: ( assign ( select 32'sb0 32'sb0 top.w ) top.g.0.c.r )
// assert: ( assign ( select 32'sb1 32'sb1 top.w ) top.g.1.c.r )
module leaf(o);
  output o;
  reg r;
  assign o = r;
  initial r = 1'b0;
endmodule
module top;
  wire [1:0] w;
  genvar i;
  generate
    for (i = 0; i < 2; i = i + 1) begin : g
      leaf c (.o(w[i]));
    end
  endgenerate
endmodule
