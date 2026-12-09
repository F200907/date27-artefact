// A negative-indexed unpacked array (`reg x[-7:7]`) scalarizes one name per
// element (naming contract #1); at a negative index that name would be
// `base.-7`, which the grammar's `id` rule cannot match (no `.` on a bare
// index). sv2vs rejects the declaration rather than picking another
// scheme.
// expect: negative-indexed unpacked array/memory
module top;
  reg [3:0] mem[-7:7];
  initial mem[0] = 4'b0;
endmodule
