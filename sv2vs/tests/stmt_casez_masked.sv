// casez treats only z (not x) as a don't-care, and that don't-care set must
// be knowable at translation time, so it comes from the item's
// elaboration-time constant: MASK clears the bits where the item has a z,
// MASKED zeros those same bits, and the comparison runs through the
// selector's own === (which reads both rails, same as plain case).
// assert: ( === ( & top.x 4'b1001 ) 4'b1000 )
module top;
  reg [3:0] x, y;
  initial begin
    x = 4'b0000;
    casez (x)
      4'b1??0: y = 4'b0001;
      default: y = 4'b0000;
    endcase
  end
endmodule
