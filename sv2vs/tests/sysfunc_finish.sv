// The other side of sysfunc_signed: a VOID system task is statement-shaped.
// `$finish` is the only one accepted, and it does not come out as a `( call )`
// -- it is the global halt, so it gets a statement of its own that the encoder
// can stop every process on. This pins the boundary the rejection draws.
// assert: ( finish )
module top;
  initial $finish;
endmodule
