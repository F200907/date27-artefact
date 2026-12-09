#pragma once
#include "slang/ast/EvalContext.h"
#include "slang/ast/Expression.h"
#include "slang/ast/statements/LoopStatements.h"
#include "slang/ast/symbols/CompilationUnitSymbols.h"
#include "slang/ast/symbols/ValueSymbol.h"
#include "slang/numeric/ConstantValue.h"
#include "slang/numeric/SVInt.h"
#include "slang/text/SourceManager.h"
#include <cstddef>
#include <cstdint>
#include <vector>

using namespace slang::ast;

// The unroller's hard stop, thrown rather than truncated to. A header can be
// foldable and still have no finite unrolling (`for (i = 0; i < 10; i = i -
// 1)`, or any loop whose step wraps the variable's width back onto its own
// start).
inline constexpr size_t maxTripCountVS = 1 << 16;

// How far the bounded unrolling goes: the fallback for a header whose legs only
// evaluate at run time (`StatementVisitor::emitBoundedForLoop`). An execution
// that needs more than this many iterations trips the trailing assert.
inline constexpr unsigned boundedUnrollLimitVS = 16;

// A `for` loop whose trip count is known at translation time, unrolled into the
// sequence of values its variable takes. The header's three legs are evaluated,
// with the loop variable bound to its current value, rather than
// pattern-matched into an operator and two constants: a step is any constant
// function of the variable (`a = (a << 1) | 1`), a bound any constant
// expression, and both carry the width and signedness the LRM gives them. A leg
// that fails to evaluate is a genuinely run-time loop.
class CanonicalLoop {
protected:
  const ValueSymbol &loopVariable;
  const Expression &stepExpr;
  const Expression &stopExpr;
  slang::SourceManager &sm;
  slang::SourceLocation loopLocation;
  EvalContext evalCtx;
  slang::ConstantValue initialValue;
  slang::bitwidth_t variableWidth;

  // the value the variable holds on entry to each iteration, and the one it
  // exits with (the value that failed the bound): what a reference after the
  // loop reads, and for a zero-iteration loop the only value there is
  std::vector<slang::SVInt> values;
  slang::SVInt exitValue;
  bool folded = false;
  size_t index = 0;

  void fold();

public:
  CanonicalLoop(const ForLoopStatement &loop, slang::SourceManager &sm);

  void initialize();
  void step();
  bool stopCondition();
  slang::SVInt getLoopValue();
  const ValueSymbol &getVariable();
};

// The variable a loop folds away, or nullptr when the loop is not in the shape
// CanonicalLoop accepts (that loop is refused when translation reaches it).
const ValueSymbol *inductionVariableOfVS(const ForLoopStatement &loop);

// Refuse a loop whose unrolling would contradict the writes it emits for
// `variable`. The unroller folds the variable into each iteration *and* emits
// the assignment each iteration performs, so a reference from outside the loop
// is fine; a second writer of the same variable, whose effect the statically
// computed trip count ignores, is not.
void checkFoldableLoopVariableVS(const ForLoopStatement &loop,
                                 const ValueSymbol &variable,
                                 slang::SourceManager &sm);
