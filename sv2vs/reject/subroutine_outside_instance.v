// expect: call to a subroutine declared outside any module instance
// A subroutine's frame sits at `<scope>.<sub>.<var>`, and
// expandCall runs the body in the instance that scope names. A subroutine
// declared in a package has no instance at all: no frame name, and no scope
// for its body to read. Unlike a cross-instance call, where the declaring
// instance supplies both.
package p;
  function [7:0] inc(input [7:0] a);
    inc = a + 8'd1;
  endfunction
endpackage
module top;
  import p::*;
  reg [7:0] y;
  initial y = inc(8'd3);
endmodule
