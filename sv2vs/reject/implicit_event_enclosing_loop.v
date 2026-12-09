// expect: @(*) read set depends on an unrolled loop variable
// `@(*)` inside an unrolled loop. The body is emitted once per iteration with
// `k` folded to that iteration's constant, but the event items carry no
// binding, so both unrollings get one identical list: it triggers on all four
// elements of `m` and names `top.k`, which the IR never assigns.
module top;
  reg [3:0] m [0:3];
  reg a, b;
  integer k;
  always begin
    for (k = 0; k < 2; k = k + 1) @(*) b = a & m[k][0];
  end
endmodule
