// 12.7.2: "If the expression evaluates to a negative, unknown or high-impedance
// value, it shall be treated as zero, and no statement shall be executed." All
// three give the empty `ls`, which still holds the one statement slot -- and
// the one flattened position -- the parent counted on.
// assert: ( ls ( := top.c 32'sb0 ) ( ls ) ( ls ) ( ls ) )
// deny: ( := top.c ( + top.c
module top;
  reg [3:0] c;
  initial begin
    c = 0;
    repeat (0) c = c + 1;
    repeat (-3) c = c + 1;
    repeat (1'bx) c = c + 1;
  end
endmodule
