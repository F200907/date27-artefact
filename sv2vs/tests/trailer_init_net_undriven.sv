// LRM 6.6 — a net with no driver reads z, where a variable reads x.
// The ( declared ) trailer carries a name and a width and nothing else, so the
// encoder is never told which names are nets; the fact travels as sigma_0
// instead. `half`'s top four bits are the shape the Lööw corpus tests with
// `=== 8'bzzzz0010`, and under the merge of x and z they passed by comparing
// the wrong value equal to the right one.
// assert: ( init top.half 8'bzzzzzzzz )
// assert: ( init top.none 4'bzzzz )
// A variable keeps the encoder's all-x fallback: no trailer line at all.
// deny: ( init top.v
// The one driver still drives, and only its own range: pinning z is a sigma_0,
// not a replacement for the assign.
// assert: ( assign ( select 32'sb11 32'sb0 top.half ) 4'b10 )
module top;
  wire [7:0] half;
  wire [3:0] none;
  reg  [3:0] v;
  assign half[3:0] = 4'd2;
endmodule
