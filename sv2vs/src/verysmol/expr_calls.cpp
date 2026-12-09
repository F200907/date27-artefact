// The call and assignment forms: the $display self-check lowering, and the
// writes an assignment expression emits.
#include "expression_visitor.hpp"

#include "exceptions.hpp"
#include "expr_emit_internal.hpp"
#include "slang/ast/Expression.h"
#include "slang/ast/expressions/AssignmentExpressions.h"
#include "slang/ast/expressions/CallExpression.h"
#include "slang/ast/expressions/ConversionExpression.h"
#include "slang/ast/expressions/LiteralExpressions.h"
#include "slang/ast/expressions/OperatorExpressions.h"
#include "slang/ast/symbols/SubroutineSymbols.h"
#include "slang/ast/types/AllTypes.h"
#include "slang/text/SourceManager.h"
#include "types.hpp"
#include <algorithm>
#include <cctype>
#include <string>
#include <string_view>

// A $display's leading word, case-insensitively and skipping only leading
// whitespace: every banner in the corpus starts with the word itself, so
// nothing else needs stripping.
static bool startsWithWordVS(std::string_view s, std::string_view word) {
  size_t i = 0;
  while (i < s.size() && std::isspace(static_cast<unsigned char>(s[i]))) {
    ++i;
  }
  s.remove_prefix(i);
  if (s.size() < word.size()) {
    return false;
  }
  return std::equal(word.begin(), word.end(), s.begin(),
                    [](unsigned char a, unsigned char b) {
                      return std::tolower(a) == std::tolower(b);
                    });
}

// A $display self-check's banner is either `upper` (PASS/FAIL) as a substring
// anywhere, case-sensitive (`$display("%7d = FAIL", h)`), or, case-
// insensitively, `lower` as the message's leading word -- a prefix, not a
// substring.
static bool matchesBannerVS(std::string_view s, std::string_view upper,
                            std::string_view lower) {
  return s.contains(upper) || startsWithWordVS(s, lower);
}

// Peel the ConversionExpression slang inserts around a ternary branch to
// unify the two arms' types (e.g. two string literals of different length):
// the literal underneath is what the banner check below cares about.
static const Expression &unwrapConversionsVS(const Expression &expr) {
  const Expression *e = &expr;
  while (e->kind == ExpressionKind::Conversion) {
    e = &e->as<ConversionExpression>().operand();
  }
  return *e;
}

// True if `expr` is a conditional expression with a PASS/FAIL banner literal
// in either branch: the shape visitCall refuses rather than lowers.
static bool isBannerConditionalVS(const Expression &expr) {
  if (expr.kind != ExpressionKind::ConditionalOp) {
    return false;
  }
  auto &cond = expr.as<ConditionalExpression>();
  for (const Expression *branch : {&cond.left(), &cond.right()}) {
    auto lit = unwrapConversionsVS(*branch).as_if<StringLiteral>();
    if (lit && (matchesBannerVS(lit->getValue(), "PASS", "pass") ||
                matchesBannerVS(lit->getValue(), "FAIL", "fail"))) {
      return true;
    }
  }
  return false;
}

void ExpressionVisitor::visitCall(const CallExpression &call) {
  if (call.isSystemCall()) {
    if (call.getSubroutineName() == "$display") {
      // A banner picked by a conditional expression (`c ? "PASSED" : "FAIL"`)
      // makes the verdict a value selected by `c`, not a branch taken by it,
      // and there is no faithful `( assert )` for that. Checked over every
      // argument, so an earlier plain-literal argument cannot shadow it.
      for (auto &arg : call.arguments()) {
        if (isBannerConditionalVS(*arg)) {
          throw UnsupportedExceptionVS(
              "$display banner chosen by a conditional expression", sm,
              arg->sourceRange.start());
        }
      }
      // exactly one statement must come out: a parent that grammatically
      // requires one (`#1 $display(...)`, `if (c) $display(...)`) would be left
      // malformed otherwise; first PASS/FAIL banner wins, else noop
      const char *emitted = nullptr;
      for (auto &arg : call.arguments()) {
        auto lit = arg->as_if<StringLiteral>();
        if (lit) {
          if (matchesBannerVS(lit->getValue(), "PASS", "pass")) {
            emitted = "( assert 1 ) ";
          } else if (matchesBannerVS(lit->getValue(), "FAIL", "fail")) {
            emitted = "( assert 0 ) ";
          }
        }
        if (emitted) {
          break;
        }
      }
      out << (emitted ? emitted : "( noop ) ");
      ++positions;
    } else if (call.getSubroutineName() == "$random" &&
               call.arguments().empty()) {
      // $random is value-returning, so it belongs in expression position: a
      // per-call-site free input, keyed by the call's IR byte offset on the
      // bmc_nuxmv side. The seeded form (`$random(seed)`) writes `seed` by
      // reference, a side effect this IR has no form for.
      out << "( call random ) ";
    } else if (!call.type->isVoid() && !evalAtElaboration(call).bad()) {
      // Constant-fold any value-returning system call slang's evaluator
      // resolves (e.g. `$bits` on a statically-known type). Safe for
      // side-effecting calls too: each is a slang `NonConstantFunction` whose
      // `eval()` returns bad without running the effect.
      emitConstant(evalAtElaboration(call), call.sourceRange.start());
    } else if (call.getSubroutineName() == "$finish") {
      // the global halt gets its own statement, not a `( call )`: the encoder
      // has to stop every process and empty the NBA queue. The optional
      // argument is dropped (LRM 20.2: a diagnostic-verbosity selector).
      out << "( finish ) ";
      ++positions;
    } else if (call.getSubroutineName() == "$monitor" ||
               call.getSubroutineName() == "$displayb" ||
               call.getSubroutineName() == "$displayh") {
      out << "( noop ) ";
      ++positions;
    } else if (isSignedCastCallVS(call) && inertCasts.contains(&call)) {
      // markInertCasts already proved this cast affects no bit of the result:
      // emit the operand directly, a substitution in place, so `positions` is
      // not incremented
      visit(*call.arguments()[0]);
    } else if (!call.type->isVoid()) {
      // A value-returning system function other than bare `$random` has no IR
      // form: dropping it would lose the cast (when not provably inert) or the
      // value (seeded `$random(seed)`); the fold above already failed here.
      throw UnsupportedExceptionVS(
          std::string(call.getSubroutineName()) + " in expression position",
          sm, call.sourceRange.start());
    } else {
      throw UnsupportedExceptionVS(call.getSubroutineName(), sm,
                                   call.sourceRange.start());
    }
  } else {
    auto *sub = std::get<const SubroutineSymbol *>(call.subroutine);
    if (sub->subroutineKind != SubroutineKind::Function) {
      throw UnsupportedExceptionVS("task call in expression position", sm,
                                   call.sourceRange.start());
    }
    // the call's value is the function's return variable; the body was
    // already inlined before the enclosing statement. The frame belongs to the
    // *declaring* instance, which for `other_inst.f()` is not this scope.
    out << subroutineVarNameVS(*sub, sub->name) << ' ';
  }
}

void ExpressionVisitor::emitUnpackedWrite(const unpacked_select_t &chain,
                                          const std::string &base, size_t dim,
                                          const char *op, const Expression &rhs,
                                          slang::SourceLocation location) {
  if (dim == chain.selectors.size()) {
    out << "( " << op << ' ' << base << ' ';
    visit(rhs);
    out << ") ";
    ++positions;
    return;
  }
  auto range = chain.ranges[dim];
  if (auto idx = tryEvalConstant(*chain.selectors[dim])) {
    if (*idx < range.lower() || *idx > range.upper()) {
      throw UnsupportedExceptionVS("unpacked array index out of range", sm,
                                   location);
    }
    emitUnpackedWrite(chain, arrayElemNameVS(base, (int32_t)*idx), dim + 1, op,
                      rhs, location);
    return;
  }
  out << "( ls ";
  bool anyElement = false;
  for (int32_t k = range.lower(); k <= range.upper(); ++k) {
    anyElement = true;
    out << "( if ( == ";
    visit(*chain.selectors[dim]);
    out << k << " ) ";
    emitUnpackedWrite(chain, arrayElemNameVS(base, k), dim + 1, op, rhs,
                      location);
    out << ") ";
    // else-less `if`: the branch and the parser-synthesised Skip for the
    // missing else. The assignment's own position is counted where it is
    // emitted, at the innermost level.
    positions += 2;
  }
  if (!anyElement) {
    // empty element range: the `ls` wrapper has no children, as in visitList
    ++positions;
  }
  out << ") ";
}

void ExpressionVisitor::visitAssignment(const AssignmentExpression &assign) {
  // `a = #5 b;` / `a <= #3 b;`: the IR has no form for timing inside an
  // assignment (only the statement-level `( delay ... )`/`( event ... )`), so
  // emitting the bare assignment would drop the timing silently
  if (assign.timingControl) {
    throw UnsupportedExceptionVS("intra-assignment timing control", sm,
                                 assign.sourceRange.start());
  }

  recordDriver(assign.left());

  // dynamic-index write into a scalarized memory: expand to one guarded
  // assignment per element (unknown index writes no element, as in Verilog)
  if (isDynamicUnpackedWrite(assign.left())) {
    auto location = assign.sourceRange.start();
    auto chain = *unpackedSelectVS(assign.left());
    auto base = unpackedBaseName(chain, "assignment to", location);
    // Every index and the RHS are each self-determined; analyze once here,
    // since all of them are re-emitted unchanged on every element below.
    for (auto *selector : chain.selectors) {
      markInertCasts(*selector);
    }
    markInertCasts(assign.right());
    emitUnpackedWrite(chain, base, 0,
                      assign.isNonBlocking() ? "<=" : ":=", assign.right(),
                      location);
    return;
  }

  if (assign.isNonBlocking()) {
    out << "( <= ";
  }
  if (assign.isBlocking()) {
    out << "( := ";
  }
  ++positions;
  // The LHS (any index/part-select offsets) and the RHS are each
  // self-determined
  markInertCasts(assign.left());
  markInertCasts(assign.right());
  {
    ModeGuardVS target(lvalueContext, true);
    visit(assign.left());
  }
  visit(assign.right());
  out << ") ";
}
