// $random is value-returning, but unlike $signed/$unsigned it has no bit
// contract to preserve -- the paper treats it as a free nondeterministic
// input, so it lowers directly into expression position as `( call random )`
// rather than being rejected. Two call sites, so bmc_nuxmv's
// per-site ghost input (keyed by IR byte offset, see ast.rs SiteId) has two
// distinct occurrences to key on, not one repeated.
//
// The second site is braced on purpose. `$random` returns `integer`, which is
// *signed*, so the bare `$random % 40` this file used to carry is a signed
// modulo -- range -39..39 in any simulator, 0..39 in the unsigned IR -- and
// sv2vs refuses it (reject/signed_random_mod.v). `{$random}` is the
// standard Verilog spelling of the 0..39 idiom, and the concatenation is what
// makes the operand unsigned, so the IR and the source agree again.
// assert: ( call random )
// assert: ( % ( concat ( call random ) ) 32'sb101000 )
module top;
  reg [31:0] r;
  reg [31:0] s;
  initial begin r = $random; s = {$random} % 40; end
endmodule
