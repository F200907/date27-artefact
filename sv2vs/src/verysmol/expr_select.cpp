// Operator, reference and select emission, and select-bound arithmetic.
#include "expression_visitor.hpp"

#include "exceptions.hpp"
#include "expr_emit_internal.hpp"
#include "slang/ast/Expression.h"
#include "slang/ast/expressions/MiscExpressions.h"
#include "slang/ast/expressions/OperatorExpressions.h"
#include "slang/ast/expressions/SelectExpressions.h"
#include "slang/ast/symbols/SubroutineSymbols.h"
#include "slang/ast/types/AllTypes.h"
#include "slang/numeric/SVInt.h"
#include "slang/text/SourceManager.h"
#include "types.hpp"
#include <algorithm>
#include <cstdint>
#include <limits>
#include <string>
#include <vector>

void ExpressionVisitor::visitBinaryOp(const BinaryExpression &binary) {
  bool needed =
      isWidthSensitiveBinaryOpVS(binary.op) && needsWidening(binary);
  ModeGuardVS widening(materializeWidening, materializeWidening || needed);
  if (binary.op == BinaryOperator::BinaryXnor) {
    // no IR token; bitwise xnor == bitwise not of xor at the same width
    out << "( ~ ( ^ ";
    visit(binary.left());
    visit(binary.right());
    out << ") ) ";
    return;
  }
  if (binary.op == BinaryOperator::Power) {
    // a power that folds stays a literal
    auto value = evalAtElaboration(binary);
    if (value.isInteger() && !value.integer().hasUnknown()) {
      emitConstant(value, binary.sourceRange.start());
      return;
    }
    // `**` has no signed reading in the IR, and Table 11-4 gives a negative
    // exponent its own answers; accepted only where it folds to a known
    // non-negative
    if (binary.right().type->isSigned() &&
        !signBitIsClearVS(evalAtElaboration(binary.right()))) {
      throw UnsupportedExceptionVS("signed exponent to **", sm,
                                   binary.sourceRange.start());
    }
  }
  if (binary.op == BinaryOperator::ArithmeticShiftRight &&
      binary.left().type->isSigned()) {
    out << "( " << signedBinaryOpTokenVS(binary.op) << ' ';
    visit(binary.left());
    visit(binary.right());
    out << ") ";
    return;
  }
  const char *token = binaryOpToken(binary.op);
  if (!token) {
    throw UnsupportedExceptionVS(std::string(binaryOpNameVS(binary.op)) +
                                     " operator",
                                 sm, binary.sourceRange.start());
  }
  // Signed only when both operands are (11.8.1), so the signed head (`/s`,
  // `>=s`) is emitted only then.
  if (isMagnitudeSensitiveOpVS(binary.op) && binary.left().type->isSigned() &&
      binary.right().type->isSigned()) {
    token = signedBinaryOpTokenVS(binary.op);
  }
  out << "( " << token << ' ';
  visit(binary.left());
  visit(binary.right());
  out << ") ";
}

void ExpressionVisitor::visitNamedValue(const NamedValueExpression &named) {
  auto &symbol = named.symbol;
  if (auto it = loopVariables.find(&symbol); it != loopVariables.end()) {
    emitConstant(slang::ConstantValue(it->second), named.sourceRange.start());
  } else if (auto res = portResolutionVS(symbol)) {
    // emit in the scope the connection was written in
    ConnectionScopeVS at(scope, *res->inst);
    visit(*res->conn);
  } else if (isElaborationConstantVS(symbol)) {
    // elaboration-time constants fold to a value rather than a name
    emitConstant(evalAtElaboration(named), named.sourceRange.start());
  } else if (auto *sub = enclosingSubroutine(symbol)) {
    // function-locals live as module-level state named <function>.<var>
    out << subroutineVarNameVS(*sub, symbol.name) << ' ';
  } else {
    out << declaredNameVS(symbol) << ' ';
  }
}

// The three cases of visitNamedValue, in the same order.
void ExpressionVisitor::visitHierarchicalValue(
    const HierarchicalValueExpression &hier) {
  if (auto res = portResolutionVS(hier.symbol)) {
    ConnectionScopeVS at(scope, *res->inst);
    visit(*res->conn);
  } else if (isElaborationConstantVS(hier.symbol)) {
    emitConstant(elaborationConstantOfVS(hier.symbol, hier.sourceRange),
                 hier.sourceRange.start());
  } else {
    out << declaredNameVS(hier.symbol) << ' ';
  }
}

void ExpressionVisitor::visitUnaryOp(const UnaryExpression &unary) {
  bool needed = isWidthSensitiveUnaryOpVS(unary.op) && needsWidening(unary);
  ModeGuardVS widening(materializeWidening, materializeWidening || needed);
  switch (unary.op) {
  case UnaryOperator::Plus:
    visit(unary.operand());
    break;
  case UnaryOperator::BitwiseNand:
  case UnaryOperator::BitwiseNor:
  case UnaryOperator::BitwiseXnor: {
    // negated reductions have no IR token; lower to ~ of the reduction
    const char *reduce = unary.op == UnaryOperator::BitwiseNand ? "u&"
                         : unary.op == UnaryOperator::BitwiseNor ? "u|"
                                                                 : "u^";
    out << "( ~ ( " << reduce << ' ';
    visit(unary.operand());
    out << ") ) ";
    break;
  }
  case UnaryOperator::Minus:
  case UnaryOperator::BitwiseNot:
  case UnaryOperator::BitwiseAnd:
  case UnaryOperator::BitwiseOr:
  case UnaryOperator::BitwiseXor:
  case UnaryOperator::LogicalNot:
    out << "( " << unaryOpToken(unary.op) << ' ';
    visit(unary.operand());
    out << ") ";
    break;
  case UnaryOperator::Preincrement:
  case UnaryOperator::Predecrement:
  case UnaryOperator::Postincrement:
  case UnaryOperator::Postdecrement:
    throw UnsupportedExceptionVS("`++`/`--` operator", sm,
                                 unary.sourceRange.start());
  }
}

void ExpressionVisitor::visitConditional(const ConditionalExpression &cond) {
  if (cond.conditions.size() != 1 || cond.conditions[0].pattern) {
    throw UnsupportedExceptionVS("pattern-matching conditional", sm,
                                 cond.sourceRange.start());
  }
  out << "( ? ";
  visit(*cond.conditions[0].expr);
  visit(cond.left());
  visit(cond.right());
  out << ") ";
}

// The two bounds of a `select`, from the two declared-range indices.
void ExpressionVisitor::emitSelectSpan(const Expression &value, int64_t a,
                                       int64_t b,
                                       slang::SourceLocation location) {
  // no declared width reaches 2^31 bits
  constexpr int64_t maxPosition = std::numeric_limits<int32_t>::max();
  auto span = selectSpanVS(value, a, b);
  if (!span) {
    if (a > maxPosition || a < -maxPosition || b > maxPosition ||
        b < -maxPosition) {
      throw UnsupportedExceptionVS("select bound too large for the IR", sm,
                                   location);
    }
    throw UnsupportedExceptionVS("packed array index out of range", sm,
                                 location);
  }
  auto [hi, lo] = *span;
  if (lo < 0) {
    // `select` bounds are unsigned positions, so a negative bit position
    // (legal Verilog, reads x) has no spelling here
    throw UnsupportedExceptionVS("negative select bound", sm, location);
  }
  if (hi > maxPosition) {
    throw UnsupportedExceptionVS("select bound too large for the IR", sm,
                                 location);
  }
  emitPosition(hi, location);
  emitPosition(lo, location);
}

// Bits needed to hold `n` as an unsigned number (at least one).
static uint32_t bitLenVS(uint64_t n) {
  uint32_t bits = 1;
  while (n > 1) {
    n >>= 1;
    ++bits;
  }
  return bits;
}

// The width a run-time position is computed at: wide enough that
// `(±index + offset) * elemWidth` is exact, and at least `bitLen(m) + 1` so
// the encoder's `dyn_geometry` can tell a position outside the word apart.
static uint32_t dynamicPositionWidthVS(uint32_t indexWidth,
                                       uint32_t declaredWidth,
                                       uint32_t elemWidth, uint32_t span,
                                       int64_t offset, bool indexDescends) {
  uint64_t padded = (uint64_t)declaredWidth + 2 * (uint64_t)(span - 1);
  uint32_t contract = bitLenVS(padded) + 1;
  if (elemWidth == 1 && offset == 0 && indexDescends) {
    return std::max(indexWidth, contract);
  }
  uint64_t magnitude = offset < 0 ? (uint64_t)-offset : (uint64_t)offset;
  uint32_t room =
      std::max(indexWidth, bitLenVS(magnitude)) + bitLenVS(elemWidth) + 2;
  return std::max(room, contract);
}

// Both bounds of a run-time select, in the canonical form `dyn_span` reads
// back: low position `(±index + offset) * elemWidth`, then that same
// expression `+ (span-1)`. Constants are spelled at `width` bits, unsigned.
void ExpressionVisitor::emitDynamicSpan(const Expression &value,
                                        const Expression &index,
                                        bool indexDescends, int64_t offset,
                                        uint32_t span,
                                        slang::SourceLocation location) {
  auto elem = (uint32_t)packedElementWidthVS(value);
  uint32_t declared = value.type->getBitWidth();
  // an index is a self-determined read even inside an lvalue
  ModeGuardVS rvalue(lvalueContext, false);
  uint32_t have = emittedWidth(index, /*materializing=*/true);
  uint32_t width = dynamicPositionWidthVS(have, declared, elem, span, offset,
                                          indexDescends);

  size_t positionsBefore = positions;
  size_t driversBefore = drivers.size();
  std::string position = captureWith([&] {
    if (elem > 1) {
      out << "( * ";
    }
    if (indexDescends) {
      // position index is `index + offset`
      if (offset != 0) {
        out << "( + ";
      }
      emitAtWidth(index, width, location);
      if (offset != 0) {
        emitWordConstant(offset, width, location);
        out << ") ";
      }
    } else {
      // ascending declaration: the position index counts down from `upper`
      out << "( - ";
      emitWordConstant(offset, width, location);
      emitAtWidth(index, width, location);
      out << ") ";
    }
    if (elem > 1) {
      emitWordConstant(elem, width, location);
      out << ") ";
    }
  });
  if (positions != positionsBefore || drivers.size() != driversBefore) {
    // both bounds carry the position, so emit the index once
    throw UnsupportedExceptionVS(
        "select position with an effect the IR would record twice", sm,
        location);
  }

  out << position;
  if (span == 1) {
    out << position;
  } else {
    out << "( + " << position;
    emitWordConstant((int64_t)span - 1, width, location);
    out << ") ";
  }
}

// A signed quantity as the unsigned `width`-bit two's-complement literal.
void ExpressionVisitor::emitWordConstant(int64_t value, uint32_t width,
                                         slang::SourceLocation location) {
  slang::SVInt bits(width, (uint64_t)value, /*isSigned=*/true);
  bits.setSigned(false);
  emitConstant(slang::ConstantValue(bits), location);
}

// `expr` at exactly `want` bits; a signed index fills with its own top bit.
void ExpressionVisitor::emitAtWidth(const Expression &expr, uint32_t want,
                                    slang::SourceLocation location) {
  ModeGuardVS materializing(materializeWidening, true);
  uint32_t have = emittedWidth(expr, /*materializing=*/true);
  size_t positionsBefore = positions;
  size_t driversBefore = drivers.size();
  std::string text = capture(expr);
  if (have >= want) {
    // dynamicPositionWidthVS never asks for less than the index's own width
    out << text;
    return;
  }
  bool signFill = expr.type->isSigned();
  if (signFill &&
      (positions != positionsBefore || drivers.size() != driversBefore)) {
    // the sign fill writes the operand twice; see emitWidening
    throw UnsupportedExceptionVS(
        "sign-extending widening of a select position", sm, location);
  }
  emitFill(text, have, want, signFill, location);
}

// Every computed bound goes out at one width, not at its source's width.
void ExpressionVisitor::emitPosition(int64_t position,
                                     slang::SourceLocation location) {
  emitConstant(slang::ConstantValue(slang::SVInt(32, (uint64_t)position,
                                                 /*isSigned=*/true)),
               location);
}

// The base name of a select into a scalarized unpacked array, once the
// select is known to name a single element.
std::string
ExpressionVisitor::unpackedBaseName(const unpacked_select_t &chain,
                                    const char *verb,
                                    slang::SourceLocation location) {
  auto base = flatName(*chain.array);
  if (!base) {
    throw UnsupportedExceptionVS(
        std::string(verb) + " non-variable unpacked array", sm, location);
  }
  if (chain.selectors.size() != chain.ranges.size()) {
    throw UnsupportedExceptionVS(
        std::string(verb) +
            " a whole dimension of an unpacked array (scalarization names "
            "elements, not rows: index every dimension)",
        sm, location);
  }
  return *base;
}

void ExpressionVisitor::emitUnpackedRead(const unpacked_select_t &chain,
                                         const std::string &base, size_t dim,
                                         slang::SourceLocation location) {
  if (dim == chain.selectors.size()) {
    out << base << ' ';
    return;
  }
  auto range = chain.ranges[dim];
  if (auto idx = tryEvalConstant(*chain.selectors[dim])) {
    if (*idx < range.lower() || *idx > range.upper()) {
      throw UnsupportedExceptionVS("unpacked array index out of range", sm,
                                   location);
    }
    emitUnpackedRead(chain, arrayElemNameVS(base, (int32_t)*idx), dim + 1,
                     location);
    return;
  }
  emitUnpackedDynamicRead(chain, base, dim, location);
}

// One level of the tree: the elements whose offset from `lower` lies in
// `[lo, hi]`, split at a power of two so the branch is a bit of the offset.
void ExpressionVisitor::emitUnpackedTree(const unpacked_select_t &chain,
                                         const std::string &base, size_t dim,
                                         const std::string &offset, int64_t lo,
                                         int64_t hi, int32_t level,
                                         slang::SourceLocation location) {
  if (lo == hi) {
    auto index = (int32_t)(chain.ranges[dim].lower() + lo);
    emitUnpackedRead(chain, arrayElemNameVS(base, index), dim + 1, location);
    return;
  }
  int64_t mid = lo + ((int64_t)1 << level);
  if (hi < mid) {
    emitUnpackedTree(chain, base, dim, offset, lo, hi, level - 1, location);
    return;
  }
  out << "( ? ( select ";
  emitPosition(level, location);
  emitPosition(level, location);
  out << offset << ") ";
  emitUnpackedTree(chain, base, dim, offset, mid, hi, level - 1, location);
  emitUnpackedTree(chain, base, dim, offset, lo, mid - 1, level - 1, location);
  out << ") ";
}

// A run-time index into a scalarized dimension: a range guard over a mux tree
// on the bits of `index - lower`, `ceil(log2 count)` deep.
//
// The guard also carries the x rule -- an x bit anywhere makes it x (11.4.4)
// and `( ? x <tree> x )` merges that x into every bit -- so it is emitted
// even where the declared range makes it vacuous.
void ExpressionVisitor::emitUnpackedDynamicRead(const unpacked_select_t &chain,
                                                const std::string &base,
                                                size_t dim,
                                                slang::SourceLocation location) {
  auto range = chain.ranges[dim];
  const Expression &index = *chain.selectors[dim];
  // handle(VariableSymbol) refuses a negative-indexed unpacked array
  int64_t lower = range.lower(), upper = range.upper();
  int64_t count = upper - lower + 1;
  if (count < 1) {
    // no declared unpacked range is empty
    emitUnknownValue(*chain.elementType);
    return;
  }

  ModeGuardVS rvalue(lvalueContext, false);
  uint32_t have = emittedWidth(index, /*materializing=*/true);
    // the guard compares against `upper`; a signed index needs one bit more
    // so the comparison's sign bit is the index's and not a bound's
  uint32_t guardWidth = std::max(
      have, bitLenVS((uint64_t)upper) + (index.type->isSigned() ? 1u : 0u));
  uint32_t offsetWidth = std::max(have, bitLenVS((uint64_t)(count - 1)));

  size_t positionsBefore = positions;
  size_t driversBefore = drivers.size();
  std::string guardIndex =
      captureWith([&] { emitAtWidth(index, guardWidth, location); });
  std::string offset = captureWith([&] {
    if (lower == 0) {
      emitAtWidth(index, offsetWidth, location);
      return;
    }
    out << "( - ";
    emitAtWidth(index, offsetWidth, location);
    emitWordConstant(lower, offsetWidth, location);
    out << ") ";
  });
  if (positions != positionsBefore || drivers.size() != driversBefore) {
    // the index is written once per node and twice in the guard
    throw UnsupportedExceptionVS(
        "unpacked array index with an effect the IR would record twice", sm,
        location);
  }

  // both bounds are non-negative, so only a signed index needs a signed head
  bool isSigned = index.type->isSigned();
  out << "( ? ( && ( " << (isSigned ? ">=s" : ">=") << ' ' << guardIndex;
  emitWordConstant(lower, guardWidth, location);
  out << ") ( " << (isSigned ? "<=s" : "<=") << ' ' << guardIndex;
  emitWordConstant(upper, guardWidth, location);
  out << ") ) ";
  emitUnpackedTree(chain, base, dim, offset, 0, count - 1,
                   (int32_t)bitLenVS((uint64_t)(count - 1)) - 1, location);
  emitUnknownValue(*chain.elementType);
  out << ") ";
}

void ExpressionVisitor::visitElementSelect(const ElementSelectExpression &sel) {
  if (auto chain = unpackedSelectVS(sel)) {
    auto location = sel.sourceRange.start();
    emitUnpackedRead(*chain, unpackedBaseName(*chain, "select on", location), 0,
                     location);
    return;
  }
  // the selector is an index into the declared range, not a position
  out << "( select ";
  if (auto idx = foldSelectPosition(sel.selector())) {
    emitSelectSpan(sel.value(), *idx, *idx, sel.sourceRange.start());
  } else {
    auto range = sel.value().type->getCanonicalType().getFixedRange();
    bool descends = range.isDescending();
    emitDynamicSpan(sel.value(), sel.selector(), descends,
                    descends ? -(int64_t)range.lower() : range.upper(),
                    (uint32_t)packedElementWidthVS(sel.value()),
                    sel.sourceRange.start());
  }
  visit(sel.value());
  out << ") ";
}

// The two bounds of a simple range select (`x[a:b]`). 11.5.1 requires both
// constant, so this is only reachable for a bound we cannot fold.
void ExpressionVisitor::emitSimpleRangeBounds(const RangeSelectExpression &sel) {
  auto left = foldSelectPosition(sel.left());
  auto right = foldSelectPosition(sel.right());
  if (left && right) {
    emitSelectSpan(sel.value(), *left, *right, sel.sourceRange.start());
    return;
  }
  throw UnsupportedExceptionVS("non-constant bound in a `[msb:lsb]` "
                               "part-select",
                               sm, sel.sourceRange.start());
}

// The two bounds of an indexed part-select (`x[base +: width]`), which slang
// hands over as base in left() and width in right(). Both directions are
// numeric on the index range (11.5.1).
void ExpressionVisitor::emitIndexedSelectBounds(
    const RangeSelectExpression &sel) {
  auto width = foldSelectPosition(sel.right());
  if (!width || *width < 1) {
    // 11.5.1 requires a positive constant width
    throw UnsupportedExceptionVS(
        "indexed part-select width is not a positive constant", sm,
        sel.right().sourceRange.start());
  }
  auto base = foldSelectPosition(sel.left());
  if (!base) {
    // the sliding window; which end is the lower position depends on the
    // declaration's direction as well as on `+:`/`-:`
    auto range = sel.value().type->getCanonicalType().getFixedRange();
    bool descends = range.isDescending();
    bool up = sel.getSelectionKind() == RangeSelectionKind::IndexedUp;
    // offset of the *low-position* index from `base`, as an index
    int64_t near = (descends == up) ? 0 : -(*width - 1);
    if (!descends) {
      near = -near;
    }
    int64_t offset = descends ? near - (int64_t)range.lower()
                              : (int64_t)range.upper() - near;
    if (*width > std::numeric_limits<int32_t>::max()) {
      throw UnsupportedExceptionVS("select bound too large for the IR", sm,
                                   sel.sourceRange.start());
    }
    emitDynamicSpan(sel.value(), sel.left(), descends, offset,
                    (uint32_t)*width * (uint32_t)packedElementWidthVS(sel.value()),
                    sel.sourceRange.start());
    return;
  }
  // bounding both operands first keeps the addition below from overflowing
  constexpr int64_t maxIndex = std::numeric_limits<int32_t>::max();
  if (*base > maxIndex || *base < -maxIndex || *width > maxIndex) {
    throw UnsupportedExceptionVS("select bound too large for the IR", sm,
                                 sel.sourceRange.start());
  }
  emitSelectSpan(sel.value(), *base,
                 selectFarEndVS(sel.getSelectionKind(), *base, *width),
                 sel.sourceRange.start());
}

void ExpressionVisitor::visitRangeSelect(const RangeSelectExpression &sel) {
  if (unpackedArrayType(sel.value())) {
    throw UnsupportedExceptionVS("range select on unpacked array", sm,
                                 sel.sourceRange.start());
  }
  out << "( select ";
  if (sel.getSelectionKind() == RangeSelectionKind::Simple) {
    emitSimpleRangeBounds(sel);
  } else {
    emitIndexedSelectBounds(sel);
  }
  visit(sel.value());
  out << ") ";
}

void ExpressionVisitor::visitConcatenation(
    const ConcatenationExpression &concat) {
  out << "( concat ";
  for (auto op : concat.operands()) {
    visit(*op);
  }
  out << ") ";
}

void ExpressionVisitor::visitReplication(const ReplicationExpression &repl) {
  auto count = evalAtElaboration(repl.count());
  if (!count.isInteger() || count.integer().hasUnknown()) {
    throw UnsupportedExceptionVS("non-constant replication count", sm,
                                 repl.count().sourceRange.start());
  }
  auto n = count.integer().as<uint64_t>().value_or(0);
  out << "( concat ";
  for (uint64_t i = 0; i < n; ++i) {
    visit(repl.concat());
  }
  out << ") ";
}
