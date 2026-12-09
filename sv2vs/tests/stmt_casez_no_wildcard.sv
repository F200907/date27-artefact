// A casez item with no z/? bits has an all-ones mask, which would be a
// no-op -- so it is elided and this lowers to plain case equality, exactly
// as a `case` item would, with no `( &` mask in the IR.
// assert: ( === top.x 4'b1010 )
// deny: ( &
module top;
  reg [3:0] x, y;
  initial begin
    x = 4'b0000;
    casez (x)
      4'b1010: y = 4'b0001;
      default: y = 4'b0000;
    endcase
  end
endmodule
