// expect: missing '(' in parameter list
// `#345` on a *module* instance is a delay specification, legal only on a gate
// or UDP instance (LRM 1800-2023 28.3); the parameter override spelling is
// `#(345)`. Icarus accepts the legacy spelling -- testcases/z1.v and z2.v, the
// corpus files this came from, exist to test exactly that -- while slang drops
// the delay and elaborates the default, so P is 1 in the AST sv2vs walks and
// every constant folded from it would have been silently wrong.
module sub;
  parameter P = 1;
  initial if (P !== 345) $display("FAILED");
endmodule

module top;
  sub #345 s1 ();
endmodule
