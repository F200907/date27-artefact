#pragma once
#include "expression_visitor.hpp"
#include "slang/ast/Statement.h"
#include "slang/ast/TimingControl.h"
#include "slang/ast/expressions/CallExpression.h"
#include "slang/ast/symbols/SubroutineSymbols.h"
#include "slang/text/SourceManager.h"
#include "types.hpp"
#include <ostream>
#include <set>
#include <vector>

namespace slang::ast {
class BlockStatement;
class StatementList;
class ConditionalStatement;
class ExpressionStatement;
class TimedStatement;
class ImmediateAssertionStatement;
class CaseStatement;
class ForLoopStatement;
class RepeatLoopStatement;
class WhileLoopStatement;
class DoWhileLoopStatement;
class ForeverLoopStatement;
class VariableDeclStatement;
class ReturnStatement;
} // namespace slang::ast

using namespace slang::ast;
class StatementVisitor {
public:
  enum Timing {
    Event = 0,
    Delay = 1,
  };

protected:
  slang::SourceManager &sm;
  std::ostream &out;
  scope_t &scope;
  Compilation &compilation;
  // bitmask of Timing kinds seen in this block; a block may legally mix them
  // (`@(posedge clk) #1 ...` nests as `( event ( clk ) ( delay 1 ... ) )`).
  int timingModes = 0;
  // Nearest enclosing statement that has a source range, maintained by
  // visit(). The only statement without one is InvalidStatement, and this is
  // what locates its refusal.
  slang::SourceRange enclosingRange;
  loopvars_t loopVariables;
  // `--loops`: emit the IR's own loop forms instead of unrolling. See
  // VerySmol::loops for what the two readings cost each other.
  bool nativeLoops;
  ExpressionVisitor visitor;

  std::set<const SubroutineSymbol *> activeInlines;
  const SubroutineSymbol *currentSubroutine = nullptr;

  // RAII wrapper for call hoisting: a statement whose expressions contain a
  // user call is emitted as `( ls <expansions> <stmt> )`.
  class Hoist {
  public:
    Hoist(std::ostream &out, bool active) : out(out), isActive(active) {
      if (isActive) {
        out << "( ls ";
      }
    }
    ~Hoist() {
      if (isActive) {
        out << ") ";
      }
    }
    bool active() const { return isActive; }
    Hoist(const Hoist &) = delete;
    Hoist &operator=(const Hoist &) = delete;

  private:
    std::ostream &out;
    bool isActive;
  };

  void setTimingMode(Timing mode);
  // splice one user call's inlined body in at the current position, wrapped in
  // its LRM 13.5.1 copy-in/copy-out assignments
  void expandCall(const CallExpression &call);
  // the checks expandCall makes before it emits anything, so a refusal never
  // leaves half an expansion behind
  void checkCallSite(const CallExpression &call, const SubroutineSymbol &sub);

  // per-kind emitters, dispatched by visit() on StatementKind
  void visitBlock(const BlockStatement &block);
  void visitList(const StatementList &ls);
  void visitConditional(const ConditionalStatement &cond);
  void visitExpressionStatement(const ExpressionStatement &s);
  void visitTimed(const TimedStatement &timed);
  void visitImmediateAssertion(const ImmediateAssertionStatement &assertion);
  void visitCase(const CaseStatement &caseStmt);
  // one arm's per-item match expression; case/casex/casez share the if-chain
  // shape and differ only here. A self-contained expression: no positions bump.
  void emitCaseMatch(CaseStatementCondition condition,
                     const Expression &selector, const Expression &item);
  void visitForLoop(const ForLoopStatement &loop);
  // the fallback path: a header whose legs are only known at run time,
  // unrolled to boundedUnrollLimitVS guarded copies plus the assert that says
  // the bound was not exhausted
  void emitBoundedForLoop(const ForLoopStatement &loop);
  // one init or step leg as a statement, hoisting its calls
  void emitLoopLeg(const Expression &leg);
  // `( if <bound>`: the opening of one guarded copy; the caller writes the
  // then-branch, the else-less Skip's position and the closing paren
  void emitLoopGuardCondition(const Expression &bound);
  void visitRepeatLoop(const RepeatLoopStatement &loop);
  // `--loops`: a `for` needs no IR form of its own, being the `while` its
  // header already describes, with the init legs before it and the step legs at
  // the end of its body (LRM 1800-2023 12.7.1's order).
  void emitNativeForLoop(const ForLoopStatement &loop);
  void visitWhileLoop(const WhileLoopStatement &loop);
  void visitDoWhileLoop(const DoWhileLoopStatement &loop);
  void visitForeverLoop(const ForeverLoopStatement &loop);
  // A native loop re-evaluates its guard every iteration, so a user call in one
  // cannot be hoisted the way `visitConditional` hoists an `if`'s: the
  // expansion would sit before the loop and run once. Refuse instead.
  void checkNativeLoopGuard(const Expression &guard,
                            slang::SourceLocation location);
  // warn when a loop cannot exit and cannot park: the process is then
  // permanently ready and time never advances, and the block can only be named
  // here
  void warnIfZeroDelaySpin(const Statement &body, bool exitless,
                           slang::SourceLocation location);
  // one unrolled iteration's assignment to the loop variable, which the fold
  // into the body would otherwise leave the IR without
  void emitLoopVariableWrite(const ValueSymbol &variable,
                             const slang::SVInt &value);
  void visitVariableDeclaration(const VariableDeclStatement &decl);
  void visitReturn(const ReturnStatement &ret);
  // emit the event items `@(*)` stands for: every net/variable the controlled
  // statement reads, per IEEE 1800-2023 9.4.2.2. Items only; caller writes
  // `event ( ... )`.
  void emitImplicitEventItems(const Statement &controlled);
  // emit one entry of an event list, carrying its edge polarity:
  //   posedge clk -> `( posedge clk )`, negedge a -> `( negedge a )`,
  //   both-edge `@(edge x)` -> `( edge x )`,
  //   level-sensitive `@(x)` (EdgeKind::None) -> the bare expr `x`.
  // polarity must survive into the IR: the queueless transition's `trigger`
  // distinguishes edges on it.
  void emitEventItem(const SignalEventControl &sig);

public:
  StatementVisitor(slang::SourceManager &sm, Compilation &compilation,
                   std::ostream &out, scope_t &scope, bool nativeLoops = false);

  // true if the expression contains any user (non-system) subroutine call
  static bool hasUserCalls(const Expression &expr);
  // every variable owned by the function scope (formals, nested locals, return
  // var)
  static void functionVariables(const Scope &scope,
                                std::vector<const VariableSymbol *> &vars);
  // emit the inlined expansion of every user call in the expression
  void inlineCallsOf(const Expression &expr);

  // names written by the statements visited so far (see driver_t)
  const std::vector<driver_t> &getDrivers() const { return visitor.drivers; }
  // flattened statement positions emitted so far; lives on the expression
  // visitor, which also emits statement forms
  size_t getPositions() const { return visitor.positions; }
  void visit(const Statement &stmt);
  // Seed enclosingRange with the block's own syntax range. slang answers a
  // procedural block whose body failed to elaborate with one InvalidStatement
  // in place of the whole body, so visit() never sees a range at all and the
  // refusal would carry neither a file nor a line.
  void encloseIn(slang::SourceRange range) { enclosingRange = range; }
  // whether this block used the given kind of timing control anywhere
  bool hasTiming(Timing mode) const;
};
