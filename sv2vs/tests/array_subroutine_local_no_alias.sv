// Scalarizing a frame array must not weld two frames onto one name.
// Two dimensions of that: two instances of the same module each declare their
// own `u0.f.tmp.<i>` / `u1.f.tmp.<i>` (a frame's scope is the
// *declaring* one), and two subroutines in one scope with same-named locals
// stay apart under their own `<fn>` segment.
// assert: top.u0.f.tmp.0[8]
// assert: top.u1.f.tmp.0[8]
// assert: top.u0.g.tmp.0[8]
// deny: top.f.tmp.0
module leaf(output reg [7:0] o);
  function [7:0] f(input [7:0] v);
    reg [7:0] tmp [0:1];
    begin tmp[0] = v; f = tmp[0]; end
  endfunction
  function [7:0] g(input [7:0] v);
    reg [7:0] tmp [0:1];
    begin tmp[0] = ~v; g = tmp[0]; end
  endfunction
  initial o = f(8'd1) ^ g(8'd2);
endmodule
module top;
  wire [7:0] a, b;
  leaf u0(a);
  leaf u1(b);
endmodule
