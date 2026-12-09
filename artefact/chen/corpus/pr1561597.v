module evidence;
   reg [4:0] y = 5'h10;
   initial begin
      #0; // wjp: wait for var initialization
      $display(y[4], y[1<<2]);
      if (y[1<<2] !== 1'b1) begin
	 $display("FAILED");
	 $finish;
      end
      $display("PASSED");
   end
endmodule
