// A subroutine's locals are module state under a <subroutine> segment (naming
// contract #2), so a *hierarchical* reference to one has to reproduce that
// segment -- the plain-reference path gets it from enclosingSubroutine, the
// hierarchical one from the symbol's own parent chain. The generate block
// contributes its own segment ahead of both, so `gen.hold.x` is
// `top.gen.hold.x` and the two paths still agree.
// assert: ( declared top.y[1] top.gen.hold.x[1] )
// assert: ( := top.y top.gen.hold.x )
// deny: ( := top.y top.x )
module top;
  reg y;
  generate
    if (1) begin: gen
      task hold;
        reg x;
        x = 1'b1;
      endtask
    end
  endgenerate
  initial begin
    gen.hold;
    y = gen.hold.x;
  end
endmodule
