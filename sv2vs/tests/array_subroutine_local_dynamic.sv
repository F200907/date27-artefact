// A *dynamic* index into a frame-local array inside an inlined body
// gets the same guarded per-element expansion a module-level memory gets --
// the lowering reaches the frame names through unpackedBaseName, so the
// reference side needs no separate spelling.
// assert: ( if ( == top.store.i 0 ) ( := top.store.mem.0 top.store.v )
// assert: ( if ( == top.store.i 1 ) ( := top.store.mem.1 top.store.v )
// deny: top.mem.0
module top;
  task store(input [7:0] v, input integer i);
    reg [7:0] mem [0:1];
    mem[i] = v;
  endtask
  initial store(8'd7, 1);
endmodule
