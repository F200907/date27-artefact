// StatementVisitor: the statement dispatcher and the control forms --
// blocks, conditionals, timing controls, assertions and case, plus the
// implicit @(*) sensitivity list.
#include "statement_visitor.hpp"
#include "exceptions.hpp"
#include "expression_visitor.hpp"
#include "refusal_names.hpp"
#include "slang/ast/ASTVisitor.h"
#include "slang/diagnostics/DiagnosticEngine.h"
#include "slang/ast/TimingControl.h"
#include "slang/ast/statements/ConditionalStatements.h"
#include "slang/ast/statements/MiscStatements.h"
#include "slang/ast/types/Type.h"
#include "slang/syntax/AllSyntax.h"
#include "slang/text/SourceManager.h"
#include "types.hpp"
#include <algorithm>
#include <set>
#include <sstream>
#include <string>

bool StatementVisitor::hasTiming(Timing mode) const {
  return (timingModes & (1 << mode)) != 0;
}

void StatementVisitor::setTimingMode(Timing mode) {
  timingModes |= 1 << mode;
}

namespace {
// The `@(*)` read set (LRM 1800-2023 9.4.2.2): all net/variable identifiers in
// the statement, except those appearing only in a nested timing control or only
// as an assignment target (an index on the LHS still counts as a read). A call
// contributes only its arguments, never what its body reads (9.2.2.2.2), so the
// set is taken from the slang AST rather than the already-inlined IR. Collected
// as expressions, not symbols: each entry is re-emitted through
// ExpressionVisitor, which owns the portmap stack and scalarization.
struct ImplicitReadCollector
    : public ASTVisitor<ImplicitReadCollector, VisitFlags::Statements |
                                                   VisitFlags::Expressions> {
  std::vector<const Expression *> reads;
  // for-loop control variables: unrolled and folded to a literal, so they never
  // appear in a trailer
  std::set<const Symbol *> folded;

  void handle(const NamedValueExpression &named) {
    record(named, named.symbol);
  }
  void handle(const HierarchicalValueExpression &hier) {
    record(hier, hier.symbol);
  }

  // an assignment reads its right-hand side, plus any index on its left
  void handle(const AssignmentExpression &assign) {
    lvalue(assign.left());
    assign.right().visit(*this);
  }

  // 9.4.2.2 exception: `@*  begin @(i) kid = b; end` is `@(b)`, not `@(b or i)`
  void handle(const TimedStatement &timed) { timed.stmt.visit(*this); }

  void handle(const ForLoopStatement &loop) {
    for (auto *v : loop.loopVars) {
      folded.insert(v);
    }
    for (auto *init : loop.initializers) {
      auto *assign = init->as_if<AssignmentExpression>();
      auto *named =
          assign ? assign->left().as_if<NamedValueExpression>() : nullptr;
      if (named) {
        folded.insert(&named->symbol);
      }
    }
    visitDefault(loop);
  }

  // 9.4.2.2: only the call's arguments count; the callee's body is not
  // traversed
  void handle(const CallExpression &call) {
    for (auto *arg : call.arguments()) {
      arg->visit(*this);
    }
  }

  void handle(const ElementSelectExpression &sel) {
    element(sel, sel.value(), &sel.selector());
  }
  void handle(const RangeSelectExpression &sel) {
    element(sel, sel.value(), nullptr);
  }

private:
  // A read through a select. A scalarized memory has no single IR name, so the
  // *select* is the read; a packed select is just a read of its base name.
  template <typename TSelect>
  void element(const TSelect &whole, const Expression &base,
               const Expression *index) {
    if (!unpackedArrayTypeVS(base)) {
      visitDefault(whole);
      return;
    }
    reads.push_back(&whole);
    if (index) {
      index->visit(*this);
    }
  }

  void record(const Expression &expr, const Symbol &symbol) {
    if (folded.contains(&symbol)) {
      return;
    }
    if (unpackedArrayTypeVS(expr)) {
      // whole-memory reference: no IR name denotes it
      return;
    }
    switch (symbol.kind) {
    case SymbolKind::Variable:
    case SymbolKind::Net:
    case SymbolKind::FormalArgument:
      reads.push_back(&expr);
      break;
    default:
      // parameters, specparams, enum values, genvars: elaboration-time
      // constants folded to literals, never a trigger
      break;
    }
  }

  // the target of an assignment is not read; its indices are
  void lvalue(const Expression &target) {
    switch (target.kind) {
    case ExpressionKind::ElementSelect: {
      auto &sel = target.as<ElementSelectExpression>();
      sel.selector().visit(*this);
      lvalue(sel.value());
      break;
    }
    case ExpressionKind::RangeSelect: {
      auto &sel = target.as<RangeSelectExpression>();
      sel.left().visit(*this);
      sel.right().visit(*this);
      lvalue(sel.value());
      break;
    }
    case ExpressionKind::Concatenation:
      for (auto *op : target.as<ConcatenationExpression>().operands()) {
        lvalue(*op);
      }
      break;
    case ExpressionKind::Conversion:
      lvalue(target.as<ConversionExpression>().operand());
      break;
    default:
      // a plain name (or something the emitter will reject anyway): not a read
      break;
    }
  }
};

// A reference, inside a read, to a variable that unrolling folds away: either
// a loop enclosing the `@(*)` (bound in the live map) or one interior to it
// (in the collector's `folded` set).
struct FoldedReadScan
    : public ASTVisitor<FoldedReadScan, VisitFlags::Expressions> {
  const loopvars_t &bound;
  const std::set<const Symbol *> &folded;
  const Expression *found = nullptr;

  FoldedReadScan(const loopvars_t &bound, const std::set<const Symbol *> &folded)
      : bound(bound), folded(folded) {}

  void handle(const NamedValueExpression &expr) { record(expr, expr.symbol); }
  void handle(const HierarchicalValueExpression &expr) {
    record(expr, expr.symbol);
  }

  void record(const ValueExpressionBase &expr, const ValueSymbol &symbol) {
    if (!found && (folded.contains(&symbol) || bound.contains(&symbol))) {
      found = &expr;
    }
  }
};
} // namespace

void StatementVisitor::emitImplicitEventItems(const Statement &controlled) {
  ImplicitReadCollector collector;
  controlled.visit(collector);

  // Items are emitted with no loop-variable binding, the statement they guard
  // once per unrolling with the binding live, so a read mentioning a folded
  // variable gives an item that disagrees with its own body. Scanned before
  // anything is written, so the refusal is never partial.
  for (auto *read : collector.reads) {
    FoldedReadScan scan(loopVariables, collector.folded);
    read->visit(scan);
    if (scan.found) {
      throw UnsupportedExceptionVS(
          "@(*) read set depends on an unrolled loop variable", sm,
          scan.found->sourceRange.start());
    }
  }

  // dedupe on the *emitted* text: the same name reached through two different
  // references is one trigger, and only the IR spelling can tell
  std::set<std::string> seen;
  for (auto *read : collector.reads) {
    std::ostringstream item;
    loopvars_t emptyLoopVars;
    ExpressionVisitor itemVisitor(sm, compilation, item, scope,
                                  emptyLoopVars);
    itemVisitor.markInertCasts(*read);
    itemVisitor.visit(*read);
    if (seen.insert(item.str()).second) {
      out << item.str();
    }
  }
}

void StatementVisitor::emitEventItem(const SignalEventControl &sig) {
  switch (sig.edge) {
  case EdgeKind::None:
    // level-sensitive @(x): the bare expr, self-delimiting as an s-expr
    visitor.markInertCasts(sig.expr);
    visitor.visit(sig.expr);
    break;
  case EdgeKind::PosEdge:
  case EdgeKind::NegEdge:
  case EdgeKind::BothEdges:
    out << (sig.edge == EdgeKind::PosEdge    ? "( posedge "
            : sig.edge == EdgeKind::NegEdge  ? "( negedge "
                                             : "( edge ");
    visitor.markInertCasts(sig.expr);
    visitor.visit(sig.expr);
    out << ") ";
    break;
  }
}

namespace {
// Appended to the three loop kinds that have an IR form but no unrolling, so
// the refusal says which flag translates them.
const char *const nativeLoopsHint = " (translated only under --loops)";

// What refused an InvalidStatement, and where.
//
// slang answers a construct it cannot elaborate with `InvalidStatement`: no
// kind, no source range, and -- because the diagnostic it emits alongside is a
// *warning* -- nothing sv2vs.cpp's error gate stopped on. That warning is the
// only record of what was refused, so the refusal quotes it and takes its
// location. `enclosing` is the nearest ancestor statement with a range, which
// bounds the search: an unrelated warning elsewhere in the file (WidthTruncate
// and friends are everywhere in the corpus) must not be picked up.
std::pair<std::string, slang::SourceLocation>
invalidStatementCause(Compilation &compilation, slang::SourceManager &sm,
                      slang::SourceRange enclosing) {
  slang::DiagnosticEngine engine(sm);
  for (auto &diag : compilation.getAllDiagnostics()) {
    if (diag.isError() || !diag.location.valid()) {
      continue;
    }
    if (diag.location < enclosing.start() || enclosing.end() < diag.location) {
      continue;
    }
    return {"elaboration refused a statement: " +
                std::string(engine.getMessage(diag.code)),
            diag.location};
  }
  return {"elaboration refused a statement and reported no reason",
          enclosing.start()};
}
} // namespace

// Dispatch on the statement kind; unsupported kinds throw. Enumerated
// explicitly so -Wswitch flags a new slang statement kind.
void StatementVisitor::visit(const Statement &stmt) {
  // InvalidStatement carries no source range at all, so the nearest ancestor
  // that has one is what locates it -- and what bounds the diagnostic search
  // in invalidStatementRefusal.
  if (stmt.sourceRange.start().valid()) {
    enclosingRange = stmt.sourceRange;
  }
  switch (stmt.kind) {
  case StatementKind::Block:
    return visitBlock(stmt.as<BlockStatement>());
  case StatementKind::List:
    return visitList(stmt.as<StatementList>());
  case StatementKind::Conditional:
    return visitConditional(stmt.as<ConditionalStatement>());
  case StatementKind::ExpressionStatement:
    return visitExpressionStatement(stmt.as<ExpressionStatement>());
  case StatementKind::Timed:
    return visitTimed(stmt.as<TimedStatement>());
  case StatementKind::ImmediateAssertion:
    return visitImmediateAssertion(stmt.as<ImmediateAssertionStatement>());
  case StatementKind::Empty:
    out << "( noop ) ";
    ++visitor.positions;
    return;
  case StatementKind::Case:
    return visitCase(stmt.as<CaseStatement>());
  case StatementKind::ForLoop:
    return visitForLoop(stmt.as<ForLoopStatement>());
  case StatementKind::RepeatLoop:
    return visitRepeatLoop(stmt.as<RepeatLoopStatement>());
  // the three loop kinds with no header to unroll; without `--loops` they stay
  // refused
  case StatementKind::WhileLoop:
    if (nativeLoops) {
      return visitWhileLoop(stmt.as<WhileLoopStatement>());
    }
    throw UnsupportedExceptionVS(statementNameVS(stmt) + nativeLoopsHint, sm,
                                 stmt.sourceRange.start());
  case StatementKind::DoWhileLoop:
    if (nativeLoops) {
      return visitDoWhileLoop(stmt.as<DoWhileLoopStatement>());
    }
    throw UnsupportedExceptionVS(statementNameVS(stmt) + nativeLoopsHint, sm,
                                 stmt.sourceRange.start());
  case StatementKind::ForeverLoop:
    if (nativeLoops) {
      return visitForeverLoop(stmt.as<ForeverLoopStatement>());
    }
    throw UnsupportedExceptionVS(statementNameVS(stmt) + nativeLoopsHint, sm,
                                 stmt.sourceRange.start());
  case StatementKind::VariableDeclaration:
    return visitVariableDeclaration(stmt.as<VariableDeclStatement>());
  case StatementKind::Return:
    return visitReturn(stmt.as<ReturnStatement>());
  case StatementKind::Invalid: {
    auto [reason, location] =
        invalidStatementCause(compilation, sm, enclosingRange);
    throw UnsupportedExceptionVS(reason, sm, location);
  }
  case StatementKind::Continue:
  case StatementKind::Break:
  case StatementKind::Disable:
  case StatementKind::PatternCase:
  case StatementKind::ForeachLoop:
  case StatementKind::ConcurrentAssertion:
  case StatementKind::DisableFork:
  case StatementKind::Wait:
  case StatementKind::WaitFork:
  case StatementKind::WaitOrder:
  case StatementKind::EventTrigger:
  case StatementKind::ProceduralAssign:
  case StatementKind::ProceduralDeassign:
  case StatementKind::RandCase:
  case StatementKind::RandSequence:
  case StatementKind::ProceduralChecker:
    throw UnsupportedExceptionVS(statementNameVS(stmt), sm,
                                 stmt.sourceRange.start());
  }
}

void StatementVisitor::visitBlock(const BlockStatement &block) {
  switch (block.blockKind) {
  case slang::ast::StatementBlockKind::Sequential:
    visit(block.body);
    break;
  case slang::ast::StatementBlockKind::JoinAll:
    throw UnsupportedExceptionVS("`fork ... join`", sm,
                                 block.sourceRange.start());
  case slang::ast::StatementBlockKind::JoinAny:
    throw UnsupportedExceptionVS("`fork ... join_any`", sm,
                                 block.sourceRange.start());
  case slang::ast::StatementBlockKind::JoinNone:
    throw UnsupportedExceptionVS("`fork ... join_none`", sm,
                                 block.sourceRange.start());
  }
}

void StatementVisitor::visitList(const StatementList &ls) {
  out << "( ls ";
  // an empty list still counts as one flattened position (Flattener::place)
  if (ls.list.empty()) {
    ++visitor.positions;
  }
  for (auto s : ls.list) {
    visit(*s);
  }
  out << ") ";
}

void StatementVisitor::visitConditional(const ConditionalStatement &cond) {
  bool needsHoist =
      std::any_of(cond.conditions.begin(), cond.conditions.end(),
                  [](const ConditionalStatement::Condition &c) {
                    return hasUserCalls(*c.expr);
                  });
  Hoist hoist(out, needsHoist);
  if (hoist.active()) {
    for (auto &c : cond.conditions) {
      inlineCallsOf(*c.expr);
    }
  }
  out << "( if ";
  ++visitor.positions;
  for (auto &c : cond.conditions) {
    // an if condition is a self-determined subtree
    visitor.markInertCasts(*c.expr);
    visitor.visit(*c.expr);
  }
  visit(cond.ifTrue);
  if (cond.ifFalse) {
    visit(*cond.ifFalse);
  } else {
    // missing else: the IR parser synthesises a Skip, which owns a position
    ++visitor.positions;
  }
  out << ") ";
}

void StatementVisitor::visitExpressionStatement(const ExpressionStatement &s) {
  Hoist hoist(out, hasUserCalls(s.expr));
  if (hoist.active()) {
    inlineCallsOf(s.expr);
    if (s.expr.kind == ExpressionKind::Call) {
      // bare call statement: the expansion is the whole effect, return value
      // discarded
      out << "( noop ) ";
      ++visitor.positions;
      return;
    }
  }
  visitor.visit(s.expr);
}

void StatementVisitor::visitTimed(const TimedStatement &timed) {
  out << "( ";
  switch (timed.timing.kind) {
  case slang::ast::TimingControlKind::Delay: {
    auto &delay = timed.timing.as<DelayControl>();
    setTimingMode(Timing::Delay);
    out << "delay ";
    visitor.markInertCasts(delay.expr);
    visitor.visit(delay.expr);
    ++visitor.positions;
    break;
  }
  case slang::ast::TimingControlKind::ImplicitEvent: {
    // `@(*)` made explicit: the IR has one event form (see
    // emitImplicitEventItems)
    setTimingMode(Timing::Event);
    out << "event ( ";
    emitImplicitEventItems(timed.stmt);
    out << ") ";
    ++visitor.positions;
    break;
  }
  case slang::ast::TimingControlKind::SignalEvent: {
    // parenthesized so the form stays parseable (bare expr* would be ambiguous)
    auto &event = timed.timing.as<SignalEventControl>();
    setTimingMode(Timing::Event);
    out << "event ( ";
    emitEventItem(event);
    out << ") ";
    ++visitor.positions;
    break;
  }
  case slang::ast::TimingControlKind::EventList: {
    auto &events = timed.timing.as<EventListControl>();
    setTimingMode(Timing::Event);
    out << "event ( ";
    for (auto *ev : events.events) {
      auto *sig = ev->as_if<SignalEventControl>();
      if (!sig) {
        throw UnsupportedExceptionVS(
            std::string(timingControlNameVS(ev->kind)) + " in an event list",
            sm, timed.sourceRange.start());
      }
      emitEventItem(*sig);
    }
    out << ") ";
    ++visitor.positions;
    break;
  }
  case slang::ast::TimingControlKind::Invalid:
  case slang::ast::TimingControlKind::RepeatedEvent:
  case slang::ast::TimingControlKind::Delay3:
  case slang::ast::TimingControlKind::OneStepDelay:
  case slang::ast::TimingControlKind::CycleDelay:
  case slang::ast::TimingControlKind::BlockEventList:
    throw UnsupportedExceptionVS(timingControlNameVS(timed.timing.kind), sm,
                                 timed.sourceRange.start());
  }
  visit(timed.stmt);
  out << ") ";
}

namespace {
// The spelling that produced this statement, for the refusal message.
const char *assertionKindName(AssertionKind kind) {
  switch (kind) {
  case AssertionKind::Assert:
    return "assert";
  case AssertionKind::Assume:
    return "assume";
  case AssertionKind::CoverProperty:
  case AssertionKind::CoverSequence:
    return "cover";
  case AssertionKind::Restrict:
    return "restrict";
  case AssertionKind::Expect:
    return "expect";
  }
  return "assertion";
}

// Whether an action-block clause carries anything. slang binds the `;` of a
// bare `assert (c);` as an Empty statement rather than leaving the clause
// null, so a null check alone would refuse every plain assertion.
bool hasAction(const Statement *action) {
  return action != nullptr && action->kind != StatementKind::Empty;
}
} // namespace

void StatementVisitor::visitImmediateAssertion(
    const ImmediateAssertionStatement &assertion) {
  // slang carries five things here and the IR's `assert` can hold one of them.
  // Each of the other four changes what the statement claims -- see
  // docs/unsupported.md.
  if (assertion.assertionKind != AssertionKind::Assert) {
    throw UnsupportedExceptionVS(
        std::string(assertionKindName(assertion.assertionKind)) + " statement",
        sm, assertion.sourceRange.start());
  }
  if (hasAction(assertion.ifTrue) || hasAction(assertion.ifFalse)) {
    throw UnsupportedExceptionVS("assertion action block", sm,
                                 assertion.sourceRange.start());
  }
  // `final` is the other spelling of a deferred assertion (LRM 16.4), so both
  // arrive with isDeferred set; name whichever was written.
  if (assertion.isDeferred) {
    throw UnsupportedExceptionVS(
        assertion.isFinal ? "final assertion" : "deferred assertion", sm,
        assertion.sourceRange.start());
  }
  Hoist hoist(out, hasUserCalls(assertion.cond));
  if (hoist.active()) {
    inlineCallsOf(assertion.cond);
  }
  out << "( assert ";
  ++visitor.positions;
  visitor.markInertCasts(assertion.cond);
  visitor.visit(assertion.cond);
  out << ") ";
}

namespace {
// casez support: the AND-mask and masked item value at width W, built bit by
// bit from the item's elaboration-time constant. A `z` bit is the don't-care
// (mask 0, masked 0); every other bit -- including `x`, which casez does *not*
// treat as a don't-care -- is a real comparison (mask 1, bit copied as-is);
// bits above the item's width are zero-extension. `hasWildcard` is true iff
// some bit was `z`.
std::pair<slang::SVInt, slang::SVInt>
casezMaskAndValue(const slang::SVInt &item, slang::bitwidth_t W,
                  bool &hasWildcard) {
  slang::SVInt mask(W, 0, false);
  slang::SVInt masked(W, 0, false);
  slang::bitwidth_t itemWidth = item.getBitWidth();
  hasWildcard = false;
  for (int32_t i = 0; i < static_cast<int32_t>(W); ++i) {
    slang::logic_t bit = static_cast<slang::bitwidth_t>(i) < itemWidth
                             ? item[i]
                             : slang::logic_t(0);
    if (exactlyEqual(bit, slang::logic_t::z)) {
      hasWildcard = true;
      continue;
    }
    mask.set(i, i, slang::SVInt(1, 1, false));
    masked.set(i, i, slang::SVInt(bit));
  }
  return {mask, masked};
}
} // namespace

void StatementVisitor::emitCaseMatch(CaseStatementCondition condition,
                                     const Expression &selector,
                                     const Expression &item) {
  switch (condition) {
  case CaseStatementCondition::Normal:
    out << "( === ";
    visitor.visit(selector);
    visitor.visit(item);
    out << ") ";
    return;
  case CaseStatementCondition::WildcardXOrZ:
    // casex: x/z are don't-cares in both operands. Under the paper's x/z merge
    // a bitwise xor is known-1 only where both sides are known and differ, so
    // reduction-or of it is 1 iff some bit truly mismatches.
    out << "( !== ( u| ( ^ ";
    visitor.visit(selector);
    visitor.visit(item);
    out << ") ) 1'b1 ) ";
    return;
  case CaseStatementCondition::WildcardJustZ: {
    // casez: only `z` is a don't-care, and that must be knowable at translation
    // time -- a runtime z is indistinguishable from a runtime x under the merge
    auto value = evalAtElaborationVS(item, compilation);
    if (!value.isInteger()) {
      throw UnsupportedExceptionVS(
          "casez item expression is not an elaboration-time constant", sm,
          item.sourceRange.start());
    }
    const slang::SVInt &itemConst = value.integer();
    slang::bitwidth_t selWidth = selector.type->getBitWidth();
    slang::bitwidth_t W = std::max(selWidth, itemConst.getBitWidth());
    if (selector.type->isSigned() && selWidth < W) {
      // sign-extension of the selector against the injected unsigned mask
      // is unhandled
      throw UnsupportedExceptionVS(
          "casez selector narrower than a signed item constant", sm,
          selector.sourceRange.start());
    }
    bool hasWildcard = false;
    auto [mask, masked] = casezMaskAndValue(itemConst, W, hasWildcard);
    if (!hasWildcard) {
      // no z/? bits: plain case equality, and no no-op mask in the IR
      out << "( === ";
      visitor.visit(selector);
      visitor.visit(item);
      out << ") ";
      return;
    }
    out << "( === ( & ";
    visitor.visit(selector);
    out << constantLiteralVS(slang::ConstantValue(mask), sm,
                             item.sourceRange.start())
        << ' ';
    out << ") "
        << constantLiteralVS(slang::ConstantValue(masked), sm,
                             item.sourceRange.start())
        << " ) ";
    return;
  }
  case CaseStatementCondition::Inside:
    break;
  }
  // visitCase already rejects Inside before any arm is emitted
  throw UnsupportedExceptionVS("`case ... inside`", sm,
                               item.sourceRange.start());
}

void StatementVisitor::visitCase(const CaseStatement &caseStmt) {
  switch (caseStmt.condition) {
  case CaseStatementCondition::Normal:
  case CaseStatementCondition::WildcardXOrZ:
  case CaseStatementCondition::WildcardJustZ:
    break;
  case CaseStatementCondition::Inside:
    throw UnsupportedExceptionVS("`case ... inside`", sm,
                                 caseStmt.sourceRange.start());
  }
  bool needsHoist = hasUserCalls(caseStmt.expr);
  for (auto item : caseStmt.items) {
    for (auto expr : item.expressions) {
      needsHoist = needsHoist || hasUserCalls(*expr);
    }
  }
  Hoist hoist(out, needsHoist);
  if (hoist.active()) {
    // selector and all item expressions are evaluated before any branch body
    // runs, so their call expansions can all be hoisted here
    inlineCallsOf(caseStmt.expr);
    for (auto item : caseStmt.items) {
      for (auto expr : item.expressions) {
        inlineCallsOf(*expr);
      }
    }
  }
  // selector and each item expression are self-determined (LRM 12.5); analyze
  // the selector once here rather than once per arm below
  visitor.markInertCasts(caseStmt.expr);
  for (auto item : caseStmt.items) {
    for (auto expr : item.expressions) {
      visitor.markInertCasts(*expr);
    }
  }
  // lowered to an if-else chain on case equality (===), in source order;
  // re-emitting the selector per label is sound, calls having been hoisted
  // above
  size_t arms = 0;
  for (auto item : caseStmt.items) {
    out << "( if ";
    ++visitor.positions;
    size_t n = item.expressions.size();
    for (size_t k = 0; k < n; ++k) {
      if (k + 1 < n) {
        out << "( || ";
      }
      emitCaseMatch(caseStmt.condition, caseStmt.expr, *item.expressions[k]);
    }
    for (size_t k = 0; k + 1 < n; ++k) {
      out << ") ";
    }
    visit(*item.stmt);
    ++arms;
  }
  if (caseStmt.defaultCase) {
    visit(*caseStmt.defaultCase);
  } else if (arms == 0) {
    out << "( noop ) ";
    ++visitor.positions;
  } else {
    // no default, at least one arm: the innermost `if` is else-less, so the
    // IR parser synthesises a Skip for it
    ++visitor.positions;
  }
  for (size_t k = 0; k < arms; ++k) {
    out << ") ";
  }
}
