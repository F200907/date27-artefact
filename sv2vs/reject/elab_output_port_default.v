// expect: only 'output' variable port declarations may have an initializer expression
// An elaboration error, not a parse error: LRM 1800-2023 23.2.2.4 allows a
// default value only on an *input* port, so slang reports the `= 1` and drops
// it, leaving an output that is x at time zero. Translating that AST anyway
// emitted a design whose own self-check (`if (x !== 1) $display("FAILED")`,
// i.e. `( assert 0 )`) is *violated* -- a counterexample manufactured from an
// input slang had already rejected. testcases/module_output_port_list_def.v
// is the corpus file this came from.
module top (
    output [31:0] x = 1
);
  initial
    if (x !== 1) $display("FAILED");
endmodule
