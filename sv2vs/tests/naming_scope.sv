// A variable's flat name is one instanceNameVS segment
// per enclosing instance. Two levels deep, so a dropped segment shows up.
// assert: top.u0.w0.r
module leaf; reg r; initial r = 1'b0; endmodule
module mid;  leaf w0(); endmodule
module top;  mid u0(); endmodule
