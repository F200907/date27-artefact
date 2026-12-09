// expect: casez item expression is not an elaboration-time constant
// casez's don't-care set (which bits are z) must be knowable at translation
// time -- under the paper's x/z merge a runtime z is indistinguishable from
// a runtime x, so a signal reference as an item, not a constant, has no
// way to be masked and is refused.
module top;
  reg [3:0] x, y, sel;
  initial begin
    x = 4'b0000;
    sel = 4'b0000;
    casez (x)
      sel: y = 4'b0001;
      default: y = 4'b0000;
    endcase
  end
endmodule
