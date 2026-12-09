// Was reject/signed_random_mod.v. The signedness a magnitude-sensitive
// operator reads need not come from a declaration: `$random` returns
// `integer`, which is signed, so this common "random value in 0..39" idiom is
// really a *signed* modulo and every simulator gives it the range -39..39.
// That is what the IR now says -- `%s` over the `( call random )`
// ghost input -- where before it was refused for want of a way to say it.
//
// The contrast that has to keep working is `{$random} % 40`
// (tests/sysfunc_random.sv): the concatenation makes the operand unsigned, so
// 11.8.1 makes the operation unsigned and the *unsigned* head is the correct
// one there. Getting these two the same way round is the whole point.
// assert: ( %s ( call random ) 32'sb101000 )
// deny: ( % ( call random )
module top;
  reg [31:0] s;
  initial s = $random % 40;
endmodule
