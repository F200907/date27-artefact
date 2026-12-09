// A subroutine declared inside a generate loop. Both iterations are
// elaborated, so both frames are declared; the loop segment keeps them apart
// (a frame's <scope> is the declaring one, and the declaring scope
// is now the iteration). Was reject/generate_scope_subroutine.v.
// assert: ( declared top.y[1] top.name_ff.0.name_func.name_func[1] top.name_ff.0.name_func.in[1] top.name_ff.1.name_func.name_func[1] top.name_ff.1.name_func.in[1] )
// assert: ( := top.y top.name_ff.0.name_func.name_func )
// deny: top.name_func
module top;
  reg y;
  genvar lpf;
  generate
    for (lpf = 0; lpf < 2; lpf = lpf + 1) begin: name_ff
      function name_func;
        input in;
        name_func = (lpf % 2) ? in : ~in;
      endfunction
    end
  endgenerate
  initial y = name_ff[0].name_func(1'b1);
endmodule
