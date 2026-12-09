module top;
  reg signed [63:0] a = 64'h12345678abcdabcd;
  reg signed [63:0] b = 64'h1234;

  initial begin
    #0; // wjp: wait for var initialization
    if (a/b !== 64'h10004c017806b)
      $display("FAILED: expected 64'h10004c017896b, got 64'h%h", a/b);
    else $display("PASSED");
  end
endmodule
