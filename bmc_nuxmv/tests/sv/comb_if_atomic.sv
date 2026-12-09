// Fixture for the translator/encoder atomic-count cross-check
// (`tests/e2e.rs`'s `simulator_order_atomic_counts_agree_with_flattening`).
// Not a holds/violated verdict pair like the rest of `tests/sv/` — this
// design exists only to give the cross-check an `always_comb` body built
// around a real `if`/`else` branch, the two shapes nothing else in this
// directory contributes: `Model::flatten`'s `if` rule (one position for the
// branch plus both arms) and the synthesised trailing `wait` an
// `always_comb` gets under `--simulator-order`.
module top(input logic sel, input logic d);
  logic y;
  always_comb begin
    if (sel)
      y = d;
    else
      y = ~d;
  end
endmodule
