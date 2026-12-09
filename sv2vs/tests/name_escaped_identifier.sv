// Escaped identifiers would land in the IR verbatim, giving a name the
// grammar's `id` rule cannot match (and that no consumer can tokenize).
// Mangling would be silently lossy, so they are rejected instead.
// expect: cannot be represented in the IR
module top;
  reg \odd~name ;
  initial \odd~name  = 1'b1;
endmodule
