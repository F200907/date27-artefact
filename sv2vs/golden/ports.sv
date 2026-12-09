// The ( inputs ) trailer. A top module's unconnected ports classify
// as free inputs (read but never driven); a connected submodule's ports resolve
// through the portmap and appear in neither trailer.
//   inputs:   top.clk (input), top.a (input vector), top.bus (undriven inout)
//   declared: top.y (driven output), top.r (internal reg), top.sq (internal
//             wire). The submodule sub's ports p/q are in neither trailer.
module sub(input wire p, output wire q);
  assign q = ~p;
endmodule

module top(input clk, input [3:0] a, output [3:0] y, inout bus);
  reg  [3:0] r;
  wire       sq;
  sub s(.p(clk), .q(sq));
  assign y = a ^ r;
  always @(posedge clk) r <= a;
endmodule
