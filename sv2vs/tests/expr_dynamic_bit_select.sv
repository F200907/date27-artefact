// A non-constant bit select emits ( select <expr> <expr> <expr> ). Today's
// grammar.pest says `select = { "select" ~ value ~ value ~ expr }`, but
// PLAN-golden-output-tests.md §1 already resolves this in the emitter's
// favour -- it widens the rule to `"select" ~ expr ~ expr ~ expr` and cites
// this exact shape (`( select top.i top.i top.x )`) as the motivating case.
// So this is a pending grammar edit, not a translator bug: the test pins the
// shape so it cannot drift before the Rust side catches up.
// assert: ( select top.i top.i top.x )
module top;
  reg [3:0] x;
  integer i;
  initial begin
    i = 2;
    x[i] = 1'b1;
  end
endmodule
