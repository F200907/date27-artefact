// flags: --loops --simulator-order
// sv2vs counts the loop forms' flattened positions by hand and nothing
// cross-checks it inside this tool, so the count is pinned here and again in
// bmc_nuxmv's `simulator_order_atomic_counts_agree_with_flattening`, which
// checks it against the encoder's own `Flattener::place` in both directions.
//
// Five positions: 1 `i = 0`, 2 the guard, 3 the delay, 4 `i = i + 1`, and 5
// the loop exit — the same synthesised `Skip` an else-less `( if … )` spends,
// which is why a `while` costs exactly what the guarded `if` it replaces did.
// assert: ( atomic 0 1 2 3 4 5 )
module top;
  reg [3:0] i;
  initial begin
    i = 4'd0;
    while (i < 4'd3) begin
      #1 i = i + 4'd1;
    end
  end
endmodule
