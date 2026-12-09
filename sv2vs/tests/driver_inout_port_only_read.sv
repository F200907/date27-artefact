// An inout port the instance never writes is not a driver of what it connects
// to. Counting the connection itself made these three bit-selects three
// drivers of `top.value`, overlapping the declaration assignment's whole-name
// one, and refused the design. `shim` only reads them back.
// assert: ( block 0 ( assign top.value 32'sb10 ) )
// deny: top.value._d0
module top;
  wire [2:0] value = 2;
  shim shim(.bit0(value[0]), .bit1(value[1]), .bit2(value[2]));
endmodule
module shim(inout wire bit0, inout wire bit1, inout wire bit2);
  wire [2:0] value = {bit2, bit1, bit0};
endmodule
