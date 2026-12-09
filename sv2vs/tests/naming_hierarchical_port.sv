// A hierarchical write to a port's internal symbol must resolve to the
// connected name, exactly like a plain reference (naming contract invariant
// 3) -- otherwise the write (`inst.x`) and the parent's own reads of the same
// wire (`b`) get two different flat names, and the
// write's name is never declared (testcases/hierspace.v).
// assert: <= a.b 1'b0
// deny: inst.x
module m(x);
  output x;
  reg x;
endmodule
module a;
  wire b;
  m inst(b);
  initial inst.x <= 1'b0;
endmodule
