( block 0 ( always ( event ( ( posedge top.clk ) ) ( ls ( ls ( := top.scale.v top.a ) ( ls ( ls ( := top.count ( + top.count 8'b1 ) ) ( noop ) ) ( := top.scale.r ( + top.scale.v top.scale.v ) ) ) ( := top.b top.scale.r ) ( noop ) ) ( ls ( := top.bump.v top.a ) ( := top.bump.v ( + top.bump.v 8'b1 ) ) ( := top.a top.bump.v ) ( noop ) ) ) ) ) )
( block 1 ( initial  ( ls ( := top.count 8'b0 ) ( ls ( := top.pulse.w 8'b1 ) ( delay 32'sb10 ( := top.y top.pulse.w ) ) ( noop ) ) ) ) )
( inputs )
( declared top.clk[1] top.a[8] top.b[8] top.y[8] top.count[8] top.scale.v[8] top.scale.r[8] top.bump.v[8] top.pulse.w[8] )
