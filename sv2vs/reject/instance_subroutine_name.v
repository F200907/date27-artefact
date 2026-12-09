// expect: is declared more than once
// A *cross-kind* flat-name collision: instance `f` and function `f` both claim
// `top.f`, so the instance's `f.x` and the function frame's `f.x` are one name.
// Illegal SystemVerilog — LRM 1800-2023 3.13(e) unifies instance names with
// functions and tasks in the module name space — but slang accepts it, which
// leaves sv2vs as the only thing standing between this and silently welded IR.
//
// This once translated, and the weld was visible in the trailer:
//   ( declared ... top.f.x[1] top.f.p[1] top.f.f[1] top.f.x[1] )
// with one block reading the instance's `x` through its port and another
// writing the frame's. vs_check passed it — a duplicate `( declared )` entry is
// not something it looks for, which is why the refusal has to happen here.
//
// The check is VerySmol::claimName. Three per-kind maps could not see this:
// the instance went into one and the subroutine frame into another, and
// nothing compared across them.
module sub(input a, output y);
  reg x;
  initial x = 1'b1;
  assign y = a & x;
endmodule

module top;
  reg a;
  wire y;
  reg q;

  sub f(.a(a), .y(y));

  function f(input p);
    reg x;
    begin
      x = p;
      f = x;
    end
  endfunction

  always @(*) q = f(a);
endmodule
