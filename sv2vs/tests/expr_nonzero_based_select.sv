// A select index is an index into the *declared range*, and a `select` bound
// is a position in the bit count `( declared v[N] )` carries. The two are the
// same number only for a `[N-1:0]` declaration, so every index is translated
// -- `index - lower` for a descending range, `upper - index` for an ascending
// one, which is a reflection rather than a shift.
// assert: ( declared top.d[2] top.a[8] top.n[4] top.w[4]
// `d` holds positions 1 and 0, so its *most significant* bit d[2] is position
// 1 and its least significant d[1] is position 0. Emitting the index verbatim
// read position 2 of a two-bit variable.
// assert: ( := top.x ( select 32'sb1 32'sb1 top.d ) )
// assert: ( := top.y ( select 32'sb0 32'sb0 top.d ) )
// deny: ( select 32'sb10 32'sb10 top.d )
// An ascending range puts a[0] at the *top*, so the ends come back ordered by
// position and not by index: a[0:3] is positions 7:4 and a[6] is position 1.
// assert: ( := ( select 32'sb111 32'sb100 top.a ) 4'b1010 )
// assert: ( := top.z ( select 32'sb1 32'sb1 top.a ) )
// `+:` ascends the *index* range from the base (11.5.1) whichever way the
// declaration runs; the translation is what the direction reaches. Indices 2,
// 3, 4 of `a` are positions 5, 4 and 3.
// assert: ( := top.q ( select 32'sb101 32'sb11 top.a ) )
// A negative lower bound is a negative *index*, not a negative position: n[-1]
// is position 0, so the declaration that the negative-bound refusal used to
// reject now translates.
// assert: ( := ( select 32'sb0 32'sb0 top.n ) 1'b1 )
// assert: ( := top.q ( select 32'sb11 32'sb0 top.n ) )
// deny: ( - 32'sb1 )
// The driver analysis translates the same way, so the two writes below stay
// the disjoint pair they are. Affine and monotone, so a conflict cannot be
// invented by measuring in index space -- but the emitter and the driver
// analysis measuring one name in two different units is what #60 spent a task
// untangling, so they share the conversion.
// assert: ( assign ( select 32'sb1 32'sb0 top.w ) 2'b1 )
// assert: ( assign ( select 32'sb11 32'sb10 top.w ) 2'b10 )
module top;
  reg [2:1] d;
  reg [0:7] a;
  reg [2:-1] n;
  wire [4:1] w;
  reg x, y, z;
  reg [2:0] q;
  assign w[2:1] = 2'b01;
  assign w[4:3] = 2'b10;
  initial begin
    d = 2'b10;
    x = d[2];
    y = d[1];
    a[0:3] = 4'b1010;
    z = a[6];
    q = a[2 +: 3];
    n[-1] = 1'b1;
    q = n[2:-1];
  end
endmodule
