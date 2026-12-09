// The ANSI spelling `output reg bar = 1` puts its initializer on slang's
// PortSymbol rather than on the internal variable, so reading only
// ValueSymbol::getInitializer() dropped it. An *unconnected* port keeps its
// name in its own instance, so there is a name to pin sigma_0 on and the
// initializer must survive. The connected case has no such name and is
// refused instead -- reject/port_connected_var_initializer.v.
// assert: ( init top.u2.bar 1'b1 )
// assert: ( init top.u3.baz 1'b1 )
module ansi (output reg bar = 1'b1);
endmodule

module split (baz);
  output baz;
  reg baz = 1'b1;
endmodule

module top;
  ansi u2 (.bar());
  split u3 (.baz());
endmodule
