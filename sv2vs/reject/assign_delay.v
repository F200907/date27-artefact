// expect: continuous-assign delay
// The `always_comb` a continuous assign becomes has no timing slot. Spelled to
// sit beside `net delay` and `gate delay`: one cause, one census row.
module top(input a, output b);
  assign #3 b = a;
endmodule
