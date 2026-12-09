( block 0 ( initial  ( ls ( if ( === top.x 4'b1 ) ( := top.y 4'b1 ) ( if ( || ( === top.x 4'b10 ) ( === top.x 4'b11 ) ) ( := top.y 4'b10 ) ( := top.y 4'b11 ) ) ) ( := top.y ( ~ ( ^ top.x ( >> top.x 32'sb1 ) ) ) ) ( := top.y ( ? ( ~ ( u& top.x ) ) ( concat ( concat ( ~ ( u^ top.x ) ) ) ( concat ( ~ ( u^ top.x ) ) ) ) 32'b100 ) ) ( := top.y ( + ( - top.x ) ( ~ ( u| top.x ) ) ) ) ) ) )
( inputs )
( declared top.x[4] top.y[4] )
