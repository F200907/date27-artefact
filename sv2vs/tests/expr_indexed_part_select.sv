// `x[base +: width]` and `x[base -: width]` carry a base and a *width*, not
// two bounds (1800-2023 11.5.1): `+:` ascends the bit range from the base and
// `-:` descends it, numerically in both cases and independent of the
// declaration's direction. Emitted as the equivalent `[hi:lo]` pair, so a
// `select` still means what it means everywhere else. Emitting left and right
// unchanged read the width as a bound: `x[5 -: 2]` became bits 5:2.
// assert: ( select 32'sb101 32'sb100 top.x )
// assert: ( select 32'sb100 32'sb11 top.x )
// deny: ( select 32'sb101 32'sb10 top.x )
// deny: ( select 32'sb11 32'sb10 top.x )
// A width of 1 is a plain bit-select, so it needs no arithmetic on the base
// and a non-constant one stays representable.
// assert: ( select top.i top.i top.x )
// deny: ( +
// deny: ( -
module top;
  reg [7:0] x;
  reg [1:0] a, b;
  reg c;
  integer i;
  initial begin
    a = x[5 -: 2];
    b = x[3 +: 2];
    i = 4;
    c = x[i +: 1];
  end
endmodule
