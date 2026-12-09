// An unpacked array declared inside a function scalarizes into the
// subroutine's frame (naming contract #2), one element name per element:
// `<declaring scope>.<fn>.<var>.<idx>`. The frame segment is the point --
// `top.tmp.0` would be a *module-level* memory, a different object.
// assert: ( declared top.pick.v[8] top.pick.pick[8] top.pick.tmp.0[8] top.pick.tmp.1[8]
// assert: ( := top.pick.tmp.0 top.pick.v )
// assert: ( := top.pick.pick top.pick.tmp.0 )
// deny: top.tmp.0
module top;
  function [7:0] pick(input [7:0] v);
    reg [7:0] tmp [0:1];
    begin
      tmp[0] = v;
      pick = tmp[0];
    end
  endfunction
  reg [7:0] r;
  initial r = pick(8'd1);
endmodule
