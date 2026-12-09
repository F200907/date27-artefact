// A plain immediate assertion is the one shape the IR's single `assert` head
// can carry, and it must stay untouched by the refusals around it --
// the demo set and the case study both rest on it. The `;` slang binds as the
// action clause of a bare `assert (c);` is not an action block, and emits
// nothing.
// assert: ( := top.c 1'b1 ) ( assert top.c )
// deny: noop
module top;
  reg c;
  initial begin
    c = 1'b1;
    assert (c);
  end
endmodule
