module a (
    output logic [7:0] v,
    input logic c
);
  logic [7:0] l;
  always @(posedge c) begin
    v <= l + 1;
    l <= l + 1;
  end
endmodule

module modules;
  reg [7:0] v1;
  reg [7:0] v2;
  reg clk;

  a m1 (
      .v(v1),
      .c(clk)
  );
  a m2 (
      .v(v2),
      .c(clk)
  );
endmodule
