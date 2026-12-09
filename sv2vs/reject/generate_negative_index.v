// expect: has no IR name
// A generate loop's iteration is named `<label>.<genvar>` — the same
// `<base>.<idx>` scheme instance arrays and scalarized memories use, chosen
// over the LRM's `<label>[<i>]` because the IR's `id` rule has no brackets.
// A negative genvar therefore spells `blk.-1`, which that rule cannot parse:
// refused at the block, the same bar valueEntries applies to a
// negative-indexed memory.
module top;
  genvar i;
  generate for (i = -1; i < 1; i = i + 1) begin : blk
    reg r;
  end endgenerate
endmodule
