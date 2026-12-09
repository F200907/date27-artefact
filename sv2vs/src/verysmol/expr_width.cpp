// ExpressionVisitor: emits an expression as its IR s-expression, dispatched
// by visit() on ExpressionKind to the per-kind methods below.
#include "expression_visitor.hpp"

#include "exceptions.hpp"
#include "expr_emit_internal.hpp"
#include "refusal_names.hpp"
#include "slang/ast/Expression.h"
#include "slang/ast/expressions/AssignmentExpressions.h"
#include "slang/ast/expressions/CallExpression.h"
#include "slang/ast/expressions/ConversionExpression.h"
#include "slang/ast/expressions/LiteralExpressions.h"
#include "slang/ast/expressions/MiscExpressions.h"
#include "slang/ast/expressions/OperatorExpressions.h"
#include "slang/ast/expressions/SelectExpressions.h"
#include "slang/ast/types/AllTypes.h"
#include "slang/numeric/SVInt.h"
#include "slang/text/SourceManager.h"
#include "types.hpp"
#include <functional>
#include <set>
#include <sstream>
#include <string>
#include <vector>

// Does this conversion fill the bits it adds with the operand's sign bit rather
// than with zeros? The encoder reads every value unsigned, so an extension
// the IR does not spell out is an extension with zeros.
//
// Which type's signedness decides the fill is recorded in the conversion's
// kind, so the mapping is: Propagated -> the target type (11.8.2), everything
// else -> the operand's own (11.8.3 in an assignment, 6.24.1 in a size cast).
static bool signExtendsVS(const ConversionExpression &conv) {
  const Type &to = *conv.type;
  const Type &from = *conv.operand().type;
  if (!to.isIntegral() || !from.isIntegral() ||
      to.getBitWidth() <= from.getBitWidth()) {
    // a narrowing conversion just drops upper bits
    return false;
  }
  return conv.conversionKind == slang::ast::ConversionKind::Propagated
             ? to.isSigned()
             : from.isSigned();
}

// ... and does it then matter? A constant with a known-clear sign bit extends
// to the same bits either way. An unknown sign bit is not exempt (11.8.4): the
// fill is a computed bit, x or z included.
bool signBitIsClearVS(const slang::ConstantValue &value) {
  if (!value.isInteger() || value.integer().getBitWidth() == 0) {
    return false;
  }
  auto &bits = value.integer();
  slang::logic_t top = bits[static_cast<int32_t>(bits.getBitWidth()) - 1];
  return !top.isUnknown() && top.value == 0;
}

// Dispatch on ExpressionKind; trivial and unsupported kinds are handled
// inline, everything else has its own method below.
void ExpressionVisitor::visit(const Expression &expr) {
  switch (expr.kind) {
  case ExpressionKind::Call:
    return visitCall(expr.as<CallExpression>());
  case ExpressionKind::Assignment:
    return visitAssignment(expr.as<AssignmentExpression>());
  case ExpressionKind::BinaryOp:
    return visitBinaryOp(expr.as<BinaryExpression>());
  case ExpressionKind::NamedValue:
    return visitNamedValue(expr.as<NamedValueExpression>());
  case ExpressionKind::HierarchicalValue:
    return visitHierarchicalValue(expr.as<HierarchicalValueExpression>());
  case ExpressionKind::UnaryOp:
    return visitUnaryOp(expr.as<UnaryExpression>());
  case ExpressionKind::ConditionalOp:
    return visitConditional(expr.as<ConditionalExpression>());
  case ExpressionKind::ElementSelect:
    return visitElementSelect(expr.as<ElementSelectExpression>());
  case ExpressionKind::RangeSelect:
    return visitRangeSelect(expr.as<RangeSelectExpression>());
  case ExpressionKind::Concatenation:
    return visitConcatenation(expr.as<ConcatenationExpression>());
  case ExpressionKind::Replication:
    return visitReplication(expr.as<ReplicationExpression>());
  case ExpressionKind::Conversion: {
    // the IR has no conversion node, so a conversion is either transparent or
    // an extension spelled out in front of the operand
    auto &conv = expr.as<ConversionExpression>();
    bool signFill = signExtendsVS(conv) &&
                    !signBitIsClearVS(evalAtElaboration(conv.operand()));
    if (materializesWidening(conv, materializeWidening)) {
      return emitWidening(conv, signFill);
    }
    if (signFill) {
      // reachable only in lvalue position, where there is no value to extend
      throw UnsupportedExceptionVS("sign-extending width conversion", sm,
                                   expr.sourceRange.start());
    }
    return visit(conv.operand());
  }
  case ExpressionKind::IntegerLiteral:
    // via emitConstant: the grammar's `value` is unsigned, and slang spells a
    // signed negative literal with a leading sign (`8'sb11111111` -> `-8'sb1`)
    return emitConstant(
        slang::ConstantValue(expr.as<IntegerLiteral>().getValue()),
        expr.sourceRange.start());
  case ExpressionKind::UnbasedUnsizedIntegerLiteral:
    // '0 '1 'x 'z (5.7.1): slang has already applied the replication to
    // `type` and getValue(). Via emitConstant, so a signed context throws
    // rather than emitting `-4'sb1`.
    return emitConstant(
        expr.as<UnbasedUnsizedIntegerLiteral>().getValue(),
        expr.sourceRange.start());
  case ExpressionKind::MinTypMax:
    // picking one of the three mintypmax delays is a tool-configuration choice
    throw UnsupportedExceptionVS("min:typ:max expression", sm,
                                 expr.sourceRange.start());
  case ExpressionKind::EmptyArgument:
    throw UnsupportedExceptionVS("omitted argument", sm,
                                 expr.sourceRange.start());
  default:
    throw UnsupportedExceptionVS(expressionNameVS(expr), sm,
                                 expr.sourceRange.start());
  }
}

// A binary op whose result depends on how its operands' bits are interpreted
// (two's complement vs magnitude). Equality and case equality are bit-for-bit.
bool isMagnitudeSensitiveOpVS(BinaryOperator op) {
  switch (op) {
  case BinaryOperator::Divide:
  case BinaryOperator::Mod:
  case BinaryOperator::ArithmeticShiftRight:
  case BinaryOperator::GreaterThanEqual:
  case BinaryOperator::GreaterThan:
  case BinaryOperator::LessThanEqual:
  case BinaryOperator::LessThan:
    return true;
  default:
    return false;
  }
}

static bool isShiftOpVS(BinaryOperator op) {
  switch (op) {
  case BinaryOperator::LogicalShiftLeft:
  case BinaryOperator::LogicalShiftRight:
  case BinaryOperator::ArithmeticShiftLeft:
  case BinaryOperator::ArithmeticShiftRight:
    return true;
  default:
    return false;
  }
}

bool isSignedCastCallVS(const CallExpression &call) {
  return call.isSystemCall() && (call.getSubroutineName() == "$signed" ||
                                 call.getSubroutineName() == "$unsigned");
}

// An operator for which a wider computation is observable: the extra bits
// (carry, product, shifted-in, complemented) survive into the result.
//
// `& | ^` are absent because zero-extending both operands and truncating the
// result leaves every bit alone; `~^` is present because complementing the
// extension turns those zeros into ones. `>> >>>` are absent too, a right shift
// only moving the extension's zeros down, but their operands still get their
// own check, which is what catches `~a >>> k`.
bool isWidthSensitiveBinaryOpVS(BinaryOperator op) {
  switch (op) {
  case BinaryOperator::Add:
  case BinaryOperator::Subtract:
  case BinaryOperator::Multiply:
  case BinaryOperator::Power:
  case BinaryOperator::Divide:
  case BinaryOperator::Mod:
  case BinaryOperator::LogicalShiftLeft:
  case BinaryOperator::ArithmeticShiftLeft:
  case BinaryOperator::BinaryXnor:
    return true;
  default:
    return false;
  }
}

// Unary counterpart: negation carries a borrow into the extension and `~`
// complements it. Reductions and `!` are 1-bit results over a self-determined
// operand (LRM 11.6.4), and unary `+` emits its operand unchanged.
bool isWidthSensitiveUnaryOpVS(UnaryOperator op) {
  return op == UnaryOperator::Minus || op == UnaryOperator::BitwiseNot;
}

// Binary ops whose result is one bit whatever their operands' widths are.
// Their own `type` cannot be read for this: under a widening context slang
// wraps the operator rather than propagating into it.
static bool isOneBitBinaryOpVS(BinaryOperator op) {
  switch (op) {
  case BinaryOperator::Equality:
  case BinaryOperator::Inequality:
  case BinaryOperator::CaseEquality:
  case BinaryOperator::CaseInequality:
  case BinaryOperator::WildcardEquality:
  case BinaryOperator::WildcardInequality:
  case BinaryOperator::GreaterThanEqual:
  case BinaryOperator::GreaterThan:
  case BinaryOperator::LessThanEqual:
  case BinaryOperator::LessThan:
  case BinaryOperator::LogicalAnd:
  case BinaryOperator::LogicalOr:
  case BinaryOperator::LogicalImplication:
  case BinaryOperator::LogicalEquivalence:
    return true;
  default:
    return false;
  }
}

// The width the IR gives this expression: Verilog's self-determined width
// rule recomputed over what `visit` actually emits. It agrees with slang's
// `type` everywhere except at a
// ConversionExpression: emitted transparently it contributes its operand's
// width, materialized it contributes its own. Kinds not listed emit something
// whose width is their own type's.
uint32_t ExpressionVisitor::emittedWidth(const Expression &node,
                                         bool materializing) {
  auto selfWidth = [](const Expression &e) -> uint32_t {
    return e.type->isIntegral() ? e.type->getBitWidth() : 0;
  };
  switch (node.kind) {
  case ExpressionKind::Conversion: {
    auto &conv = node.as<ConversionExpression>();
    if (materializesWidening(conv, materializing)) {
      return selfWidth(conv);
    }
    return emittedWidth(conv.operand(), materializing);
  }
  case ExpressionKind::BinaryOp: {
    auto &bin = node.as<BinaryExpression>();
    if (bin.op == BinaryOperator::Power) {
      // a folded power is a literal of the whole expression's type; an emitted
      // `**` head takes its left operand's width (11.4.10)
      auto value = evalAtElaborationVS(node, compilation);
      if (value.isInteger() && !value.integer().hasUnknown()) {
        return selfWidth(node);
      }
      return emittedWidth(bin.left(), materializing);
    }
    if (isShiftOpVS(bin.op)) {
      return emittedWidth(bin.left(), materializing);
    }
    if (isOneBitBinaryOpVS(bin.op)) {
      return 1;
    }
    uint32_t left = emittedWidth(bin.left(), materializing);
    uint32_t right = emittedWidth(bin.right(), materializing);
    return left > right ? left : right;
  }
  case ExpressionKind::UnaryOp: {
    auto &un = node.as<UnaryExpression>();
    switch (un.op) {
    case UnaryOperator::Minus:
    case UnaryOperator::BitwiseNot:
    case UnaryOperator::Plus:
      return emittedWidth(un.operand(), materializing);
    default:
      // reductions and logical not: 1 bit
      return 1;
    }
  }
  case ExpressionKind::ConditionalOp: {
    auto &cond = node.as<ConditionalExpression>();
    uint32_t left = emittedWidth(cond.left(), materializing);
    uint32_t right = emittedWidth(cond.right(), materializing);
    return left > right ? left : right;
  }
  default:
    return selfWidth(node);
  }
}

// LRM 1800-2023 11.6.1: an operand's width can be context-determined, wider
// than the expression it was written as, which slang records by wrapping the
// operand in a ConversionExpression. Width is defined bottom-up, so where the
// widening is observable it has to be written into the expression itself.
// Refuses when even materializing leaves the operator narrower than the context
// made it.
bool ExpressionVisitor::needsWidening(const Expression &node) {
  if (!node.type->isIntegral()) {
    return false;
  }
  uint32_t want = node.type->getBitWidth();
  if (emittedWidth(node, materializeWidening) >= want) {
    return false;
  }
  if (emittedWidth(node, /*materializing=*/true) < want) {
    throw UnsupportedExceptionVS("context-determined width extension", sm,
                                 node.sourceRange.start());
  }
  return true;
}

bool ExpressionVisitor::materializesWidening(const ConversionExpression &conv,
                                             bool materializing) {
  const Type &to = *conv.type;
  const Type &from = *conv.operand().type;
  if (lvalueContext || !to.isIntegral() || !from.isIntegral() ||
      to.getBitWidth() <= from.getBitWidth()) {
    // an assignment target, or a narrowing conversion, which just drops bits
    return false;
  }
  // materialized either because the context needs the extra width or because
  // the fill is not the zeros the IR would extend with anyway
  return materializing ||
         (signExtendsVS(conv) &&
          !signBitIsClearVS(evalAtElaboration(conv.operand())));
}

void ExpressionVisitor::emitZeroBits(uint32_t n) {
  out << n << "'b" << std::string(n, '0') << ' ';
}

std::string ExpressionVisitor::captureWith(const std::function<void()> &emit) {
  // the buffer is swapped rather than a second visitor built: the emission has
  // to see this visitor's scope, inert casts, loop variables and driver list
  std::ostringstream buffer;
  struct BufferGuard {
    std::ostream &stream;
    std::streambuf *saved;
    BufferGuard(std::ostream &stream, std::streambuf *buf)
        : stream(stream), saved(stream.rdbuf(buf)) {}
    ~BufferGuard() { stream.rdbuf(saved); }
  } guard(out, buffer.rdbuf());
  emit();
  return buffer.str();
}

std::string ExpressionVisitor::capture(const Expression &expr) {
  return captureWith([&] { visit(expr); });
}

// The extension itself, in front of the operand it extends:
//
//   zero fill  ( concat <W-w>'b0...0 <operand> )
//   sign fill  ( concat ( select <msb> <msb> <op> ) ... <operand> )
//              with W-w copies of that select
//
// The fill bit is computed, not constant (11.8.2/11.8.3), and the IR has no
// replication head, so it is one `select` of the top bit per added bit.
// `concat` forwards bits positionally, which is what makes the fill right for
// a `z` top bit and not only for `0`/`1`/`x`. The operand is therefore written
// once per added bit; one that emits a statement position or a driver is
// refused below.
void ExpressionVisitor::emitWidening(const ConversionExpression &conv,
                                     bool signFill) {
  // A conversion of a constant is a constant, and slang spells a negative
  // signed value with a leading sign (`32'shffffffff` as `-32'sb1`), which the
  // grammar's unsigned `value` cannot carry. Spelled unsigned: this constant is
  // already at the width its context gave it, so there is nothing to widen.
  auto folded = evalAtElaboration(conv);
  if (folded.isInteger() &&
      folded.integer().getBitWidth() == conv.type->getBitWidth()) {
    slang::SVInt bits = folded.integer();
    bits.setSigned(false);
    if (auto literal = tryConstantLiteralVS(slang::ConstantValue(bits))) {
      out << *literal << ' ';
      return;
    }
  }

  const Expression &operand = conv.operand();
  uint32_t want = conv.type->getBitWidth();
  // not the operand's declared width but what the emission is wide: the number
  // the fill bits sit on top of, and the position the top bit is at
  uint32_t have = emittedWidth(operand, /*materializing=*/true);
  if (have != operand.type->getBitWidth()) {
    // the operand's own emission is already short of the type this extension
    // is measured against, so the fill would sit on the wrong bit
    throw UnsupportedExceptionVS(signFill ? "sign-extending width conversion"
                                          : "context-determined width extension",
                                 sm, conv.sourceRange.start());
  }

  size_t positionsBefore = positions;
  size_t driversBefore = drivers.size();
  std::string text;
  {
    // every widening below this one is materialized too, so `have` is the
    // width this fill was computed against
    ModeGuardVS materializing(materializeWidening, true);
    text = capture(operand);
  }
  if (signFill && (positions != positionsBefore ||
                   drivers.size() != driversBefore)) {
    // the sign fill writes the operand twice, which would duplicate a
    // statement position or a driver
    throw UnsupportedExceptionVS("sign-extending width conversion", sm,
                                 conv.sourceRange.start());
  }

  emitFill(text, have, want, signFill, conv.sourceRange.start());
}

void ExpressionVisitor::emitFill(const std::string &text, uint32_t have,
                                 uint32_t want, bool signFill,
                                 slang::SourceLocation location) {
  uint32_t fill = want - have;
  out << "( concat ";
  if (!signFill) {
    emitZeroBits(fill);
  } else {
    for (uint32_t i = 0; i < fill; ++i) {
      out << "( select ";
      emitPosition(have - 1, location);
      emitPosition(have - 1, location);
      out << text << ") ";
    }
  }
  out << text << ") ";
}

bool ExpressionVisitor::analyzeCastSubtree(
    const Expression &node, std::vector<const CallExpression *> &casts) {
  switch (node.kind) {
  case ExpressionKind::BinaryOp: {
    auto &bin = node.as<BinaryExpression>();
    // A magnitude-sensitive operator records the cast's effect itself,
    // slang having propagated the cast's signedness into the operand types
    // visitBinaryOp reads, so the cast above it is inert. A widening still
    // poisons the subtree (the Conversion case below): there the sign decides
    // which bits get added.
    bool bad = analyzeCastSubtree(bin.left(), casts);
    if (isShiftOpVS(bin.op)) {
      // LRM 11.6.4: shift amount is self-determined
      markInertCasts(bin.right());
    } else {
      bad |= analyzeCastSubtree(bin.right(), casts);
    }
    return bad;
  }
  case ExpressionKind::UnaryOp: {
    auto &un = node.as<UnaryExpression>();
    switch (un.op) {
    case UnaryOperator::Minus:
    case UnaryOperator::BitwiseNot:
    case UnaryOperator::Plus:
      // sign-preserving, width-preserving: stay in the same subtree
      return analyzeCastSubtree(un.operand(), casts);
    default:
      // reductions, logical-not, inc/dec: LRM 11.6.4 self-determined operand
      markInertCasts(un.operand());
      return false;
    }
  }
  case ExpressionKind::ConditionalOp: {
    auto &cond = node.as<ConditionalExpression>();
    for (auto &c : cond.conditions) {
      // the condition is self-determined; the branches share this subtree's
      // context, already extended to the ternary's result width
      markInertCasts(*c.expr);
    }
    bool bad = analyzeCastSubtree(cond.left(), casts);
    bad |= analyzeCastSubtree(cond.right(), casts);
    return bad;
  }
  case ExpressionKind::Concatenation:
    for (auto *op : node.as<ConcatenationExpression>().operands()) {
      markInertCasts(*op);
    }
    return false;
  case ExpressionKind::Replication: {
    auto &repl = node.as<ReplicationExpression>();
    markInertCasts(repl.count());
    markInertCasts(repl.concat());
    return false;
  }
  case ExpressionKind::ElementSelect: {
    auto &sel = node.as<ElementSelectExpression>();
    markInertCasts(sel.value());
    markInertCasts(sel.selector());
    return false;
  }
  case ExpressionKind::RangeSelect: {
    auto &sel = node.as<RangeSelectExpression>();
    markInertCasts(sel.value());
    markInertCasts(sel.left());
    markInertCasts(sel.right());
    return false;
  }
  case ExpressionKind::Conversion: {
    // Only a widening conversion can change which bits a cast's sign choice
    // reaches; narrowing just drops upper bits.
    auto &conv = node.as<ConversionExpression>();
    bool widened = conv.type->isIntegral() && conv.operand().type->isIntegral() &&
                   conv.type->getBitWidth() > conv.operand().type->getBitWidth();
    return widened || analyzeCastSubtree(conv.operand(), casts);
  }
  case ExpressionKind::Call: {
    auto &call = node.as<CallExpression>();
    if (isSignedCastCallVS(call)) {
      casts.push_back(&call);
      // the cast's operand is itself self-determined by its own type
      markInertCasts(*call.arguments()[0]);
      return false;
    }
    // any other call: arguments are their own self-determined contexts
    for (auto *arg : call.arguments()) {
      markInertCasts(*arg);
    }
    return false;
  }
  case ExpressionKind::NamedValue:
  case ExpressionKind::HierarchicalValue:
  case ExpressionKind::IntegerLiteral:
    // leaves: a context needing more width wraps the leaf in Conversion above
    return false;
  default:
    // unrecognized shape: refuse to vouch
    return true;
  }
}

void ExpressionVisitor::markInertCasts(const Expression &boundary) {
  std::vector<const CallExpression *> casts;
  bool bad = analyzeCastSubtree(boundary, casts);
  if (!bad) {
    for (auto *c : casts) {
      inertCasts.insert(c);
    }
  }
}
