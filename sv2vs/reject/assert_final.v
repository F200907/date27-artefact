// expect: final assertion
// The other spelling of a deferred assertion (LRM 16.4): checked in the
// reactive region, after the time step has settled. Same wrong verdict as
// reject/assert_deferred.v, and slang reports it with isDeferred set too --
// this pins that the message still names what was written.
module top;
  reg c;
  initial begin
    c = 1'b0;
    assert final (c);
  end
endmodule
