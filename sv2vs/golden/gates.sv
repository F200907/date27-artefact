// basic gate primitives lowered to continuous assigns: every gate kind, an
// N-ary fold, a multi-output buf, a bit-select terminal, and a gate inside a
// child module (its terminals resolve through the port connections)
module leaf(input p, input q, output r);
  nand n1 (r, p, q);
endmodule

module top(input a, input b, input c, input i, output o1, output o2);
  wire w_and, w_or, w_xor, w_nand, w_nor, w_xnor, w_not, w_leaf;
  wire [1:0] pair;

  and  g_and  (w_and,  a, b, c);
  or   g_or   (w_or,   a, b, c);
  xor  g_xor  (w_xor,  a, b);
  nand g_nand (w_nand, a, b);
  nor  g_nor  (w_nor,  a, b);
  xnor g_xnor (w_xnor, a, b);
  not  g_not  (w_not,  i);
  buf  g_buf  (o1, o2, i);

  // bit-selects on both sides, and an expression as an input terminal
  and  g_sel  (pair[0], a, b);
  or   g_expr (pair[1], a & c, b);

  leaf u (.p(a), .q(b), .r(w_leaf));
endmodule
