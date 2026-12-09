module top;
  reg [79:0] data = 0;

  initial begin
    #0; // wjp: wait for var initialization
    data = data + 80'h12345678901234567890;
    if (data !== 80'h12345678901234567890) $display("FAILED");
    else $display("PASSED");
  end
endmodule
