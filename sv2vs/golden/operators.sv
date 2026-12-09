// case lowering to === if-chains, lowered operators (xnor, negated
// reductions, constant power, unsigned >>>), conditional, replication
module top;
  reg [3:0] x, y;
  initial begin
    case (x)
      4'h1: y = 4'b1;
      4'b0010, 4'b0011: y = 4'b10;
      default: y = 4'b11;
    endcase
    y = x ~^ (x >>> 1);
    y = ~&x ? {2{~^x}} : 2 ** 2;
    y = -x + (~|x);
  end
endmodule
