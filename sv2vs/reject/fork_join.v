// expect: `fork ... join`
// A fork is several processes with one label; the IR's block is one process.
module top;
  reg a, b;
  initial fork
    a = 1'b1;
    b = 1'b1;
  join
endmodule
