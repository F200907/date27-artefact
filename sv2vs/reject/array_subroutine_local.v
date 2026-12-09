// expect: unpacked array/memory as a subroutine argument
// A frame *local* array scalarizes (tests/array_subroutine_local.sv); a frame
// *formal* cannot. LRM 13.5.1 copy-in and copy-out are one assignment per
// argument, and there is no per-element form for them at the call site: the
// actual is an expression, not necessarily a name to scalarize. Refused where
// the frame is declared, so an uncalled subroutine is refused too.
module top;
  task fill(input reg [7:0] src [0:1]);
    reg [7:0] r;
    r = src[0];
  endtask
  reg [7:0] m [0:1];
  initial fill(m);
endmodule
