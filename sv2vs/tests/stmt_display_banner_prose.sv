// The banner match is a leading-word prefix, not a substring, precisely so a
// $display that only mentions "failure" in prose does not become an
// assertion -- the corpus has real examples of this shape (a diagnostic
// printed alongside, not instead of, the real verdict), and this is the
// case a naive case-insensitive `contains` would get wrong.
// assert: ( noop )
// deny: ( assert 0 )
// deny: ( assert 1 )
module top;
  initial $display("configured to avoid failure");
endmodule
