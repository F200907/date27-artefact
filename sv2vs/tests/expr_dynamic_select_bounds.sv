// A select bound is a *position*, and where the index is only known at
// run time the translation from index to position has to go into the IR. The
// grammar always allowed that (`select ~ expr ~ expr ~ expr`); what was
// missing was a width wide enough that the arithmetic cannot wrap a high
// index onto a valid low position, and a second bound the encoder can read a
// constant width off.
//
// The pair is emitted canonically: the low bound, then that same expression
// `+ (span-1)` -- 11.5.1 makes a part-select's width constant even where its
// position is not, and this is where the encoder gets to see it.
//
// A `[N-1:0]` vector of one-bit elements needs no correction at all, so the
// index goes out as it stands: the one shape that was always lowerable, and
// widening it would change IR that is already right.
// assert: ( := top.p ( select top.i top.i top.x ) )
// A descending range that does not start at zero corrects by `index - lower`,
// at 35 bits so that i = 0 lands *below* zero -- and so reads x -- instead of
// wrapping onto position 2^32-1. The index is signed, so the fill is its own
// top bit.
// assert: ( := top.q ( select ( + ( concat ( select 32'sb11111 32'sb11111 top.i ) ( select 32'sb11111 32'sb11111 top.i ) ( select 32'sb11111 32'sb11111 top.i ) top.i ) 35'b11111111111111111111111111111111111 ) ( + ( concat
// An ascending range reflects rather than shifts: `upper - index`.
// assert: ( := top.r ( select ( - 35'b111 ( concat ( select 32'sb11111 32'sb11111 top.i ) ( select 32'sb11111 32'sb11111 top.i ) ( select 32'sb11111 32'sb11111 top.i ) top.i ) ) ( - 35'b111 ( concat
// The sliding window: the second bound is the first plus `width - 1`.
// assert: ( := top.s ( select top.i ( + top.i 32'b11 ) top.x ) )
// `-:` slides the other way, so it is the *low* bound that moves -- by -3,
// spelled as the 35-bit two's complement the encoder reads positions in.
// assert: ( := top.t ( select ( + ( concat ( select 32'sb11111 32'sb11111 top.i ) ( select 32'sb11111 32'sb11111 top.i ) ( select 32'sb11111 32'sb11111 top.i ) top.i ) 35'b11111111111111111111111111111111101 ) ( + ( +
// A packed multi-dimensional array is flattened, so an outer index scales by
// the element width: the multiply that used to have nowhere to go.
// assert: ( := top.u ( select ( * ( concat ( select 32'sb11111 32'sb11111 top.i ) ( select 32'sb11111 32'sb11111 top.i ) ( select 32'sb11111 32'sb11111 top.i ) ( select 32'sb11111 32'sb11111 top.i ) ( select 32'sb11111 32'sb11111 top.i ) top.i ) 37'b100 ) ( + ( * ( concat
// An unscaled index into `v` would name element 2's bits as position 2.
// deny: ( select top.i top.i top.v )
module top;
  reg [7:0] x;
  reg [2:1] d;
  reg [0:7] a;
  reg [3:0][3:0] v;
  reg p, q, r;
  reg [3:0] s, t, u;
  integer i;
  initial begin
    i = 2;
    p = x[i];
    q = d[i];
    r = a[i];
    s = x[i +: 4];
    t = x[i -: 4];
    u = v[i];
  end
endmodule
