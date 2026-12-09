// casex treats x and z as don't-cares in *both* operands. Under the paper's
// x/z merge (main.tex:138) that predicate is exactly "bit is unknown", so
// the per-item match becomes a masked xor: a bitwise ^ is a known 1 only
// where both sides are known and differ, u| reduces that to a single known
// 1 iff any bit disagrees, and !== against 1'b1 is then always itself known.
// deny: case
// assert: ( !== ( u| ( ^ top.x 4'b1zz0 ) ) 1'b1 )
module top;
  reg [3:0] x, y;
  initial begin
    x = 4'b0000;
    casex (x)
      4'b1??0: y = 4'b0001;
      default: y = 4'b0000;
    endcase
  end
endmodule
