// instance arrays, port slicing, portmap chain, hierarchical refs
// (the smoke test in sv2vs/docs/naming-contract.md)
module leaf(input wire x, output reg z);
  always @(x) z = ~x;
endmodule

module mid(input wire a, output wire b);
  leaf l(.x(a), .z(b));
  reg probe;
  always @(a) probe = a;
endmodule

module top;
  reg  [1:0] s;
  wire [1:0] t;
  mid m[1:0] (.a(s), .b(t));
  initial begin
    s = 2'b10;
    if (m[0].probe == 1'b0) $display("PASS");
  end
endmodule
