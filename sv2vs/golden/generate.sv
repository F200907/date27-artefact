// Generate scopes and the names they contribute (naming contract #1), the
// companion to hierarchy.sv's instances and ports.
//
// Expect: `outer[i].inner[j]` nests to `top.outer.<i>.inner.<j>.…`; an
// unnamed conditional generate is `genblk<n>` (referenced only by its own
// members — naming one from outside is what slang warns about, so
// tests/naming_generate_unnamed_scope.sv carries that case); a module instantiated in a
// loop gets one flat name per iteration, and so does the leaf state under it;
// and every hierarchical reference in the initial block reproduces exactly
// the name its declaration emitted — a `top.q`, `top.r` or `top.c.…` here
// (no generate segment) would mean the reference side and the declaration
// side had come apart.
module leaf(o);
  output o;
  reg r;
  assign o = r;
  initial r = 1'b1;
endmodule

module top;
  wire [1:0] w;
  reg clk;
  genvar i, j;

  generate
    for (i = 0; i < 2; i = i + 1) begin : outer
      reg [1:0] q;
      leaf c (.o(w[i]));
      for (j = 0; j < 2; j = j + 1) begin : inner
        reg r;
        always @(clk) r = 1'b0;
      end
    end
    if (1) begin
      reg s;
    end
    if (1) begin : cond
      reg t;
    end
  endgenerate

  initial begin
    outer[0].q = 2'b01;
    outer[1].q = 2'b10;
    cond.t = outer[0].inner[1].r;
    if (outer[1].inner[0].r !== outer[1].c.r) cond.t = 1'b0;
  end
endmodule
