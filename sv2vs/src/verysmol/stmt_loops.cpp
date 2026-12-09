// StatementVisitor: loops and the remaining leaf statements. Canonical and
// bounded for-loops, repeat, local variable declarations and return.
#include "statement_visitor.hpp"
#include "canonical_loop.hpp"
#include "../logger.hpp"
#include "exceptions.hpp"
#include "expression_visitor.hpp"
#include "slang/ast/ASTContext.h"
#include "slang/ast/ASTVisitor.h"
#include "slang/ast/EvalContext.h"
#include "slang/ast/symbols/VariableSymbols.h"
#include "slang/ast/types/Type.h"
#include "slang/syntax/AllSyntax.h"
#include "slang/text/SourceManager.h"
#include "statement_visitor_internal.hpp"
#include "types.hpp"
#include <optional>
#include <string>

// The write the fold replaces: the loop variable's value at each iteration is a
// constant known here, so `( := v <literal> )` says what the source's init and
// step legs do. The literal carries the variable's declared width and drops the
// sign, for initLiteralVS's reason.
void StatementVisitor::emitLoopVariableWrite(const ValueSymbol &variable,
                                             const slang::SVInt &value) {
  std::string name = currentSubroutine
                         ? subroutineVarNameVS(*currentSubroutine, variable.name)
                         : declaredNameVS(variable);
  slang::SVInt bits = value.resize(variable.getType().getBitWidth());
  bits.setSigned(false);
  out << "( := " << name << ' '
      << constantLiteralVS(slang::ConstantValue(bits), sm, variable.location)
      << " ) ";
  ++visitor.positions;
}

// One expression leg of a `for` header emitted as a statement, with the call
// hoisting every other statement position gets. Deliberately does *not* call
// markInertCasts: an assignment is not one self-determined subtree, and the
// assignment emitter already analyses its two sides separately.
void StatementVisitor::emitLoopLeg(const Expression &leg) {
  Hoist hoist(out, hasUserCalls(leg));
  if (hoist.active()) {
    inlineCallsOf(leg);
  }
  visitor.visit(leg);
}

// The bound, in the one position the IR reads as a condition. Emitted once per
// guard rather than hoisted to a temporary: the body may write what the bound
// reads.
void StatementVisitor::emitLoopGuardCondition(const Expression &bound) {
  out << "( if ";
  ++visitor.positions;
  visitor.markInertCasts(bound);
  visitor.visit(bound);
}

// A `for` whose trip count is only known at run time, unrolled to a static
// maximum with each copy guarded by the loop's own condition:
//
//   ( ls <init>
//        ( if <bound> ( ls <body> <step> ) )   x boundedUnrollLimitVS
//        ( if <bound> ( assert 1'b0 ) ) )
//
// Faithful for every execution that takes at most `boundedUnrollLimitVS`
// iterations, and loud rather than silently wrong past it: the trailing guard
// asserts false exactly when the loop would have run once more.
//
// The loop variable is not folded on this path (`loopVariables` stays empty),
// so `checkFoldableLoopVariableVS` is not called here either.
void StatementVisitor::emitBoundedForLoop(const ForLoopStatement &loop) {
  // one list, so the loop occupies exactly one statement slot in its parent
  out << "( ls ";
  // nothing to emit for the header-declared shape (`for (integer i = e; …)`):
  // slang carries the initializer in the enclosing block's
  // VariableDeclStatement
  for (auto *init : loop.initializers) {
    emitLoopLeg(*init);
  }
  for (unsigned iteration = 0; iteration < boundedUnrollLimitVS; ++iteration) {
    emitLoopGuardCondition(*loop.stopExpr);
    out << "( ls ";
    visit(loop.body);
    for (auto *step : loop.steps) {
      emitLoopLeg(*step);
    }
    out << ") ";
    // no else: the IR parser synthesises a Skip, which owns a position
    ++visitor.positions;
    out << ") ";
  }
  // read as in the guards above, so an x/z bound is false and does not fire
  emitLoopGuardCondition(*loop.stopExpr);
  out << "( assert 1'b0 ) ";
  ++visitor.positions; // the assert
  ++visitor.positions; // and the Skip the else-less guard synthesises
  out << ") ";         // the guard
  out << ") ";         // the list
}

void StatementVisitor::visitForLoop(const ForLoopStatement &loop) {
  // `--loops` takes every `for`, foldable header or not
  if (nativeLoops) {
    emitNativeForLoop(loop);
    return;
  }
  std::optional<CanonicalLoop> canonicalLoop;
  try {
    canonicalLoop.emplace(loop, sm);
    // fold before anything is written: the fallback below has to start from an
    // empty output
    canonicalLoop->initialize();
  } catch (const RunTimeLoopExceptionVS &) {
    emitBoundedForLoop(loop);
    return;
  }
  checkFoldableLoopVariableVS(loop, canonicalLoop->getVariable(), sm);
  const ValueSymbol &variable = canonicalLoop->getVariable();
  // one list, or `#1 for(...)` over three iterations gives `( delay e s s s )`,
  // which does not parse
  out << "( ls ";
  for (canonicalLoop->initialize(); canonicalLoop->stopCondition();
       canonicalLoop->step()) {
    emitLoopVariableWrite(variable, canonicalLoop->getLoopValue());
    loopVariables[&variable] = canonicalLoop->getLoopValue();
    visit(loop.body);
  }
  // the value the loop exits with, which is what a reference after the loop
  // reads; for a zero-iteration loop the init leg's write is the only one
  emitLoopVariableWrite(variable, canonicalLoop->getLoopValue());
  out << ") ";
  loopVariables.erase(&variable);
}

// The one loop kind `--loops` does not affect: `repeat (<constant>)` is a
// canonical unroll with the trip count written out in the source, so a
// constant count is the whole loop (12.7.2).
void StatementVisitor::visitRepeatLoop(const RepeatLoopStatement &loop) {
  // the root scope, not a symbol: the count is a constant expression whose
  // symbols slang has already resolved
  EvalContext ctx(ASTContext(compilation.getRoot(), LookupLocation::max));
  slang::ConstantValue count = loop.count.eval(ctx);
  if (!count.isInteger()) {
    throw UnsupportedExceptionVS("repeat count is not a constant integer", sm,
                                 loop.count.sourceRange.start());
  }
  // A negative, x or z count is zero trips (12.7.2). `as<int64_t>` fails on
  // x/z and on a value too wide to be a trip count; a negative count is
  // clamped by the loop bound below.
  int64_t trips = count.integer().as<int64_t>().value_or(0);
  // the unrolled bodies share one statement slot, exactly as visitForLoop's
  out << "( ls ";
  if (trips <= 0) {
    // an empty list still counts as one flattened position (Flattener::place)
    ++visitor.positions;
  }
  for (int64_t i = 0; i < trips; ++i) {
    visit(loop.body);
  }
  out << ") ";
}

namespace {
// Does this loop body contain a timing control anywhere? A body that has one
// parks the process, so time advances and the loop is not a spin; a parked
// position contributes no in-run successor, so an `( atomic … )` set over it is
// not a divergence either.
struct LoopTimingScan : public ASTVisitor<LoopTimingScan, VisitFlags::Statements> {
  bool found = false;
  void handle(const TimedStatement &timed) {
    found = true;
    visitDefault(timed);
  }
};

// A guard that is constant and true, i.e. `while (1)`. Anything that fails to
// fold, and anything folding to zero, x or z, is not this.
bool guardIsConstantTrueVS(const Expression &guard, Compilation &compilation) {
  EvalContext ctx(ASTContext(compilation.getRoot(), LookupLocation::max));
  slang::ConstantValue value = guard.eval(ctx);
  return value && value.isTrue();
}
} // namespace

void StatementVisitor::checkNativeLoopGuard(const Expression &guard,
                                            slang::SourceLocation location) {
  if (hasUserCalls(guard)) {
    throw UnsupportedExceptionVS(
        "user function call in a loop guard: its expansion would be emitted "
        "before the loop and run once, not on every iteration",
        sm, location);
  }
}

void StatementVisitor::warnIfZeroDelaySpin(const Statement &body, bool exitless,
                                           slang::SourceLocation location) {
  if (!exitless) {
    return;
  }
  LoopTimingScan scan;
  body.visit(scan);
  if (scan.found) {
    return;
  }
  // emitted, not refused: the process is permanently ready and time never
  // advances, and this is the only place the offending block can be named
  LOG(Warn) << "loop with no exit and no timing control: the process is "
               "permanently ready and time never advances ("
            << sm.getFileName(location) << '#' << sm.getLineNumber(location)
            << ':' << sm.getColumnNumber(location) << ')' << std::endl;
}

// `( while <guard> <body> )`. Positions: the guard's own, the body's, and the
// exit, on which the flattener spends a synthesised `Skip`.
void StatementVisitor::visitWhileLoop(const WhileLoopStatement &loop) {
  checkNativeLoopGuard(loop.cond, loop.sourceRange.start());
  warnIfZeroDelaySpin(loop.body, guardIsConstantTrueVS(loop.cond, compilation),
                      loop.sourceRange.start());
  out << "( while ";
  ++visitor.positions; // the guard
  visitor.markInertCasts(loop.cond);
  visitor.visit(loop.cond);
  visit(loop.body);
  ++visitor.positions; // the exit the flattener synthesises
  out << ") ";
}

// `( dowhile <guard> <body> )` -- same positions as a `while`, in the order
// 12.7.5 gives them.
void StatementVisitor::visitDoWhileLoop(const DoWhileLoopStatement &loop) {
  checkNativeLoopGuard(loop.cond, loop.sourceRange.start());
  warnIfZeroDelaySpin(loop.body, guardIsConstantTrueVS(loop.cond, compilation),
                      loop.sourceRange.start());
  out << "( dowhile ";
  ++visitor.positions; // the guard
  visitor.markInertCasts(loop.cond);
  visitor.visit(loop.cond);
  visit(loop.body);
  ++visitor.positions; // the exit the flattener synthesises
  out << ") ";
}

// `( forever <body> )` -- no guard and no exit, so it costs no position of its
// own: the body is the whole loop.
void StatementVisitor::visitForeverLoop(const ForeverLoopStatement &loop) {
  warnIfZeroDelaySpin(loop.body, /*exitless=*/true, loop.sourceRange.start());
  out << "( forever ";
  visit(loop.body);
  out << ") ";
}

// `--loops`' reading of a `for`, which needs no IR form of its own:
//
//   ( ls <init> ( while <bound> ( ls <body> <step> ) ) )
//
// 12.7.1's order exactly. A header with no bound (`for (;;)`) is a `forever`,
// there being no guard to emit.
void StatementVisitor::emitNativeForLoop(const ForLoopStatement &loop) {
  // one list, so the loop occupies exactly one statement slot in its parent
  out << "( ls ";
  // nothing to emit for the header-declared shape (`for (integer i = e; …)`):
  // slang carries the initializer in the enclosing block's
  // VariableDeclStatement
  for (auto *init : loop.initializers) {
    emitLoopLeg(*init);
  }
  if (loop.stopExpr) {
    checkNativeLoopGuard(*loop.stopExpr, loop.sourceRange.start());
    warnIfZeroDelaySpin(loop.body,
                        guardIsConstantTrueVS(*loop.stopExpr, compilation),
                        loop.sourceRange.start());
    out << "( while ";
    ++visitor.positions; // the guard
    visitor.markInertCasts(*loop.stopExpr);
    visitor.visit(*loop.stopExpr);
  } else {
    warnIfZeroDelaySpin(loop.body, /*exitless=*/true, loop.sourceRange.start());
    out << "( forever ";
  }
  out << "( ls ";
  visit(loop.body);
  for (auto *step : loop.steps) {
    emitLoopLeg(*step);
  }
  out << ") "; // the body list
  if (loop.stopExpr) {
    ++visitor.positions; // the exit the flattener synthesises
  }
  out << ") "; // the while/forever
  out << ") "; // the outer list
}

void StatementVisitor::visitVariableDeclaration(
    const VariableDeclStatement &decl) {
  auto &var = decl.symbol;
  // block-locals are declared as module-level state by VerySmol's
  // VariableSymbol handler; here only the initializer has an effect
  auto *init = var.getInitializer();
  if (!init) {
    out << "( noop ) ";
    ++visitor.positions;
    return;
  }
  Hoist hoist(out, hasUserCalls(*init));
  if (hoist.active()) {
    inlineCallsOf(*init);
  }
  std::string name = currentSubroutine
                         ? subroutineVarNameVS(*currentSubroutine, var.name)
                         : declaredNameVS(var);
  out << "( := " << name << ' ';
  ++visitor.positions;
  visitor.markInertCasts(*init);
  visitor.visit(*init);
  out << ") ";
}

void StatementVisitor::visitReturn(const ReturnStatement &ret) {
  if (!currentSubroutine) {
    throw UnsupportedExceptionVS("`return` outside a subroutine", sm,
                                 ret.sourceRange.start());
  }
  // An inlined `return` does not cut off the statements after it -- an accepted
  // gap. For a task with copy-out the trailing statements run, and *then* the
  // formal is copied back over the caller's variable.
  if (hasCopyOutArguments(*currentSubroutine)) {
    throw UnsupportedExceptionVS("return inside a task with output arguments",
                                 sm, ret.sourceRange.start());
  }
  if (!ret.expr) {
    out << "( noop ) ";
    ++visitor.positions;
    return;
  }
  Hoist hoist(out, hasUserCalls(*ret.expr));
  if (hoist.active()) {
    inlineCallsOf(*ret.expr);
  }
  out << "( := "
      << subroutineVarNameVS(*currentSubroutine, currentSubroutine->name)
      << ' ';
  ++visitor.positions;
  visitor.markInertCasts(*ret.expr);
  visitor.visit(*ret.expr);
  out << ") ";
}
