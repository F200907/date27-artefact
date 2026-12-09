// The variable/net analogue: one `val` per iteration, each with its own flat
// name, and the hierarchical writes `blk[0].val` / `blk[1].val` land on the
// names the declarations produced. Was reject/generate_var_collision.v.
// assert: ( declared top.blk.0.val[2] top.blk.1.val[2] )
// assert: ( := top.blk.0.val 2'b1 )
// assert: ( := top.blk.1.val 2'b10 )
module top;
  genvar i;
  generate for (i = 0; i < 2; i = i + 1) begin : blk
    reg [1:0] val;
  end endgenerate
  initial begin blk[0].val = 2'b01; blk[1].val = 2'b10; end
endmodule
