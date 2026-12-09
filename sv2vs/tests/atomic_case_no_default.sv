// flags: --simulator-order
// #32 S6: `case` has no IR form -- it lowers to an if-chain over `===`
// compares (stmt_case_lowered.sv). With no `default` and at least one arm,
// the innermost lowered `if` is else-less, so it costs its arms plus the
// synthesised-Skip extra, same as atomic_if_no_else.sv.
//
// Hand derivation, innermost-out:
//   inner if  (arm 2, no default): 1 (if) + 1 (:=) + 1 (synth Skip) = 3
//   outer if  (arm 1):             1 (if) + 1 (:=) + 3 (inner if)   = 5
//   ls wraps [ := x, outer if ]:    1 (:= x)  + 5                   = 6
// assert: ( atomic 0 1 2 3 4 5 6 )
module top;
  reg [1:0] x;
  reg y;
  initial begin
    x = 2'b01;
    case (x)
      2'b00: y = 1'b1;
      2'b01: y = 1'b0;
    endcase
  end
endmodule
