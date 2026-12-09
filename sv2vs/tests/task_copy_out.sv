// LRM 13.5.1: task arguments are copy-in at entry and copy-out at return, so
// an output formal is written *back* over the actual after the body, and an
// inout formal is copied both ways. The frame is named like a function's
// (naming contract #2): <scope>.<task>.<formal>.
// assert: ( := top.pair.i top.a )
// assert: ( := top.pair.io top.b )
// assert: ( := top.b top.pair.io )
// assert: ( := top.y top.pair.o )
// deny: ( := top.pair.o top.y )
module top;
  reg [7:0] a, b, y;
  task pair(input [7:0] i, inout [7:0] io, output [7:0] o);
    begin
      o = i + io;
      io = io + 8'd1;
    end
  endtask
  initial pair(a, b, y);
endmodule
