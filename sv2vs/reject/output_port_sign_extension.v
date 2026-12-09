// expect: sign-extending width conversion at an output port
// IEEE 1800-2023 11.8.3 extends the value leaving a port to the net it drives
// with the *port's* signedness, so `wide` is 16'hffff here and not 16'h00ff.
// Port resolution turns `o` into `top.wide`, which means the IR
// holds no expression for the port boundary at all -- what it holds is
// whatever writes the port, and the extension would have to be applied to
// every such write, including partial ones that must not be extended at all.
// The input direction is not affected: slang binds the connection expression
// through a conversion there, and that one is materialized
// (tests/expr_signed_widening.sv).
module top;
  wire signed [15:0] wide;
  sub s(wide);
  initial begin
    #1;
    if (wide !== 16'hffff) $display("FAILED"); else $display("PASSED");
  end
endmodule

module sub(o);
  output signed [7:0] o;
  assign o = -1;
endmodule
