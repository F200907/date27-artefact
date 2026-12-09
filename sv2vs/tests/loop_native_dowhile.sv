// flags: --loops
// LRM 1800-2023 12.7.5 runs the body once before the first test, so
// `do … while` is its own IR head rather than `S ; while (e) S` — a
// duplicated body would double the process's position count, which
// `( atomic … )` indexes into.
// assert: ( dowhile ( < top.i 4'b11 ) ( := top.i ( + top.i 4'b1 ) ) )
module top;
  reg [3:0] i;
  initial begin
    i = 4'd0;
    do begin
      i = i + 4'd1;
    end while (i < 4'd3);
  end
endmodule
