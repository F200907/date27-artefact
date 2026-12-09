// expect: continuous-assign drive strength
// A drive strength on a continuous assign only ever matters when it
// arbitrates between drivers -- and now that drivers are resolved, dropping
// it would silently answer with the wire table where the design resolves by
// strength: `supply1` beats `pull1`, so this net is 1 and not x.
module top;
  reg a, b;
  wire w;
  assign (supply1, supply0) w = a;
  assign (pull1, pull0)     w = b;
  initial begin a = 1'b1; b = 1'b0; end
endmodule
