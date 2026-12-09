// ExpressionVisitor: the net-driver analysis. Every write visited is recorded
// here as a driver_t (types.hpp); VerySmol::mergeDrivers later rejects a net
// driven by two blocks. Only nets are tracked; see the driver_t comment in
// types.hpp for why.
#include "expression_visitor.hpp"

#include "slang/ast/Expression.h"
#include "slang/ast/expressions/ConversionExpression.h"
#include "slang/ast/expressions/MiscExpressions.h"
#include "slang/ast/expressions/OperatorExpressions.h"
#include "slang/ast/expressions/SelectExpressions.h"
#include "slang/ast/types/AllTypes.h"
#include "slang/text/SourceManager.h"
#include "types.hpp"
#include <algorithm>
#include <limits>

const FixedSizeUnpackedArrayType *unpackedArrayTypeVS(const Expression &expr) {
  return expr.type->getCanonicalType().as_if<FixedSizeUnpackedArrayType>();
}

const FixedSizeUnpackedArrayType *
ExpressionVisitor::unpackedArrayType(const Expression &expr) {
  return unpackedArrayTypeVS(expr);
}

const Type *unpackedDimsVS(const Type &type,
                           std::vector<slang::ConstantRange> &dims) {
  const Type *elem = &type;
  while (auto *array =
             elem->getCanonicalType().as_if<FixedSizeUnpackedArrayType>()) {
    dims.push_back(array->range);
    elem = &array->elementType;
  }
  return elem;
}

void unpackedElemNamesVS(std::string_view base,
                         const std::vector<slang::ConstantRange> &dims,
                         std::vector<std::string> &names) {
  // odometer over the dimensions, last one fastest
  std::vector<int32_t> index;
  for (auto range : dims) {
    index.push_back(range.lower());
  }
  for (;;) {
    std::string name(base);
    for (int32_t k : index) {
      name = arrayElemNameVS(name, k);
    }
    names.push_back(std::move(name));
    size_t d = dims.size();
    while (d > 0 && ++index[d - 1] > dims[d - 1].upper()) {
      index[d - 1] = dims[d - 1].lower();
      --d;
    }
    if (d == 0) {
      return;
    }
  }
}

std::optional<unpacked_select_t> unpackedSelectVS(const Expression &expr) {
  auto *sel = expr.as_if<ElementSelectExpression>();
  if (!sel || !unpackedArrayTypeVS(sel->value())) {
    return std::nullopt;
  }
  unpacked_select_t chain;
  // walk outside in: `mem[i][j]`'s outer select consumes the last
  // dimension, so the selectors come out reversed and are flipped below
  for (;;) {
    chain.selectors.push_back(&sel->selector());
    auto *inner = sel->value().as_if<ElementSelectExpression>();
    if (!inner || !unpackedArrayTypeVS(inner->value())) {
      chain.array = &sel->value();
      break;
    }
    sel = inner;
  }
  std::reverse(chain.selectors.begin(), chain.selectors.end());
  chain.elementType = unpackedDimsVS(*chain.array->type, chain.ranges);
  return chain;
}

int32_t packedElementWidthVS(const Expression &expr) {
  auto &type = expr.type->getCanonicalType();
  if (!type.isPackedArray()) {
    return 1;
  }
  return (int32_t)type.getArrayElementType()->getBitWidth();
}

bool indexIsPositionVS(const Expression &expr) {
  auto range = expr.type->getCanonicalType().getFixedRange();
  return range.isDescending() && range.lower() == 0;
}

std::optional<std::pair<int64_t, int64_t>>
selectSpanVS(const Expression &expr, int64_t a, int64_t b) {
  constexpr int64_t maxIndex = std::numeric_limits<int32_t>::max();
  if (a > maxIndex || a < -maxIndex || b > maxIndex || b < -maxIndex) {
    return std::nullopt;
  }
  auto &type = expr.type->getCanonicalType();
  int64_t width = packedElementWidthVS(expr);
  auto range = type.getFixedRange();
  if (width > 1 && (a < range.lower() || a > range.upper() ||
                    b < range.lower() || b > range.upper())) {
    return std::nullopt;
  }
  // ConstantRange::translateIndex, computed in int64: the lowest index of the
  // declared range sits at the bottom of the storage whichever way the range
  // runs, so `[0:3]` puts v[0] at the top. Its own int32 arithmetic would
  // overflow on an absurd index (`foo[2147483647]` of a `reg [1:-10]`). The
  // ends come back ordered by position, not by index.
  auto translate = [&](int64_t index) {
    return range.isDescending() ? index - range.lower() : range.upper() - index;
  };
  int64_t pa = translate(a) * width;
  int64_t pb = translate(b) * width;
  return std::pair{std::max(pa, pb) + width - 1, std::min(pa, pb)};
}

int64_t selectFarEndVS(RangeSelectionKind kind, int64_t left, int64_t right) {
  switch (kind) {
  case RangeSelectionKind::IndexedUp:
    return left + right - 1;
  case RangeSelectionKind::IndexedDown:
    return left - right + 1;
  case RangeSelectionKind::Simple:
    break;
  }
  return right;
}

bool ExpressionVisitor::isDynamicUnpackedWrite(const Expression &lhs) {
  auto chain = unpackedSelectVS(lhs);
  // any dimension indexed at runtime needs the guarded expansion:
  // `mem[0][j]` has a constant outermost selector and is still dynamic
  return chain && std::any_of(chain->selectors.begin(), chain->selectors.end(),
                              [&](const Expression *selector) {
                                return !tryEvalConstant(*selector);
                              });
}

void ExpressionVisitor::recordDriver(const Expression &lhs) {
  if (suppressAssignFlags) {
    // inside an inlined function body: the write targets the function's own
    // module-level state, which every call site legitimately writes
    return;
  }
  addDriver(lhs, lhs.sourceRange.start());
}

// Whether a write to this target drives a net. Only nets are driver-checked
// (see driver_t).
//
// A port's internal **net** counts, and is followed out to the signal the
// instantiation site named: that net's drivers are the continuous assigns
// inside the instance, and each is one physical driver of the connected
// signal. A port's internal **variable** does not — its writers are not
// drivers at all, several always blocks writing one reg being ordinary
// Verilog; the one driver is the variable-to-net conversion at the port
// itself, which VerySmol::handle(InstanceSymbol) registers. Keeping those two
// on opposite sides of this line is what makes every physical driver register
// exactly once, at a site that has a renameable target.
bool ExpressionVisitor::drivesNet(const Expression &target) {
  auto *symbol = referencedSymbolVS(target);
  return symbol && symbol->kind == SymbolKind::Net;
}

std::optional<std::pair<int32_t, int32_t>>
ExpressionVisitor::selectPositions(const Expression &sel) {
  auto positions = [](std::optional<std::pair<int64_t, int64_t>> span)
      -> std::optional<std::pair<int32_t, int32_t>> {
    if (!span) {
      return std::nullopt;
    }
    // selectSpanVS orders its ends by position, high first
    return std::pair{(int32_t)span->second, (int32_t)span->first};
  };
  if (auto *range = sel.as_if<RangeSelectExpression>()) {
    // left()/right() are two bounds only for a simple range; for `+:`/`-:`
    // they are a base and a width (11.5.1, as in visitRangeSelect).
    auto l = foldSelectPosition(range->left());
    auto r = foldSelectPosition(range->right());
    if (!l || !r) {
      return std::nullopt;
    }
    int64_t far = selectFarEndVS(range->getSelectionKind(), *l, *r);
    // declared-range indices, not bit positions: the driven bits are the ones
    // the emitter will translate them to (emitSelectSpan)
    return positions(selectSpanVS(range->value(), *l, far));
  }
  auto &elem = sel.as<ElementSelectExpression>();
  auto idx = foldSelectPosition(elem.selector());
  if (!idx) {
    return std::nullopt;
  }
  return positions(selectSpanVS(elem.value(), *idx, *idx));
}

void ExpressionVisitor::pushDriver(const Expression &base, bool whole,
                                   int32_t lo, int32_t hi,
                                   slang::SourceLocation location) {
  auto *symbol = referencedSymbolVS(base);
  if (!symbol) {
    return;
  }
  if (auto res = portResolutionVS(*symbol)) {
    // A port's internal net has no storage of its own: the span
    // is the connection expression's, written at the instantiation site and
    // therefore resolved in that scope. Recursion carries a driver through a
    // chain of any depth and registers it once, at the bottom.
    ConnectionScopeVS at(scope, *res->inst);
    offsetDriver(*res->conn, whole, lo, hi, location);
    return;
  }
  if (symbol->kind != SymbolKind::Net) {
    return;
  }
  drivers.push_back(
      (driver_t){declaredNameVS(*symbol), whole, lo, hi, location});
}

void ExpressionVisitor::offsetDriver(const Expression &conn, bool whole,
                                     int32_t lo, int32_t hi,
                                     slang::SourceLocation location) {
  if (whole) {
    // the whole port is driven, so the whole of whatever it connects to is
    addDriver(conn, location);
    return;
  }
  switch (conn.kind) {
  case ExpressionKind::Conversion:
    offsetDriver(conn.as<ConversionExpression>().operand(), whole, lo, hi,
                 location);
    return;
  case ExpressionKind::RangeSelect:
  case ExpressionKind::ElementSelect: {
    auto &value = conn.kind == ExpressionKind::RangeSelect
                      ? conn.as<RangeSelectExpression>().value()
                      : conn.as<ElementSelectExpression>().value();
    // the port's position 0 sits at the connection's own bottom, so a
    // child-side position is that plus the connection's offset
    if (auto span = selectPositions(conn)) {
      pushDriver(value, false, span->first + lo, span->first + hi, location);
    } else {
      pushDriver(value, true, 0, 0, location);
    }
    return;
  }
  case ExpressionKind::Concatenation:
    // A sub-range of a concatenation may straddle operands, and one driver_t
    // cannot say so. Widen to every operand, whole: an invented conflict
    // refuses a design that is legal, a lost one accepts IR that is wrong.
    addDriver(conn, location);
    return;
  default:
    pushDriver(conn, false, lo, hi, location);
    return;
  }
}

// decompose an assignment target into the flat names (and bit ranges) it
// drives; anything whose base name cannot be resolved is skipped, which can
// only lose a conflict, never invent one
void ExpressionVisitor::addDriver(const Expression &lhs,
                                  slang::SourceLocation location) {
  switch (lhs.kind) {
  case ExpressionKind::Concatenation:
    for (auto *op : lhs.as<ConcatenationExpression>().operands()) {
      addDriver(*op, location);
    }
    return;
  case ExpressionKind::Conversion:
    addDriver(lhs.as<ConversionExpression>().operand(), location);
    return;
  case ExpressionKind::RangeSelect:
  case ExpressionKind::ElementSelect: {
    auto &value = lhs.kind == ExpressionKind::RangeSelect
                      ? lhs.as<RangeSelectExpression>().value()
                      : lhs.as<ElementSelectExpression>().value();
    // unpacked arrays are always variables, so they are never driver-checked
    if (unpackedArrayType(value) || !drivesNet(value)) {
      return;
    }
    // A bound that will not fold leaves the write whole-target, which can only
    // invent a conflict, never lose one.
    if (auto span = selectPositions(lhs)) {
      pushDriver(value, false, span->first, span->second, location);
    } else {
      pushDriver(value, true, 0, 0, location);
    }
    return;
  }
  default:
    if (drivesNet(lhs)) {
      pushDriver(lhs, true, 0, 0, location);
    }
    return;
  }
}
