// VerySmol: gate primitives. Maps a basic gate type to the fold operation
// its output is, and emits the primitive as a continuous assign.
#include "verysmol.hpp"
#include "../logger.hpp"
#include "exceptions.hpp"
#include "expression_visitor.hpp"
#include "refusal_names.hpp"
#include "slang/ast/Compilation.h"
#include "slang/ast/Expression.h"
#include "slang/ast/Symbol.h"
#include "slang/ast/expressions/ConversionExpression.h"
#include "statement_visitor.hpp"
#include "types.hpp"
#include <optional>
#include <sstream>

// The basic logic gates (LRM 28.4): a fold over the input terminals, with the
// whole fold inverted for the negating flavours (`nand` is not a fold of
// negations). `buf`/`not` have no fold, only the inversion count: `not` is one
// `~` and `buf` is two, Table 28-3 sending a `z` input to `x` through either.
struct gate_op_t {
  const char *fold; // binary IR token, nullptr for buf/not
  int inversions;   // number of `~` wraps around the fold/terminal
};

// nullopt for everything that is not a basic logic gate: the switch-level
// families (`*mos`, `tran*`, `bufif*`/`notif*`, `pullup`/`pulldown`) and
// user-defined primitives, which need net resolution or a state table. Keyed on
// slang's primitiveKind, which also fixes the terminal shape: NInput is one
// output first then N inputs, NOutput is N outputs then one input last.
static std::optional<gate_op_t> basicGateOpVS(const PrimitiveSymbol &prim) {
  switch (prim.primitiveKind) {
  case PrimitiveSymbol::NInput:
    if (prim.name == "and") {
      return gate_op_t{"&", 0};
    }
    if (prim.name == "nand") {
      return gate_op_t{"&", 1};
    }
    if (prim.name == "or") {
      return gate_op_t{"|", 0};
    }
    if (prim.name == "nor") {
      return gate_op_t{"|", 1};
    }
    if (prim.name == "xor") {
      return gate_op_t{"^", 0};
    }
    if (prim.name == "xnor") {
      return gate_op_t{"^", 1};
    }
    return std::nullopt;
  case PrimitiveSymbol::NOutput:
    if (prim.name == "buf") {
      return gate_op_t{nullptr, 2};
    }
    if (prim.name == "not") {
      return gate_op_t{nullptr, 1};
    }
    return std::nullopt;
  default:
    return std::nullopt;
  }
}

// The expression a gate terminal really names. slang binds an output terminal
// as an lvalue, wrapped in an AssignmentExpression whose right side is a
// placeholder -- the same shape a module output port connection has, which
// connectionTargetVS unwraps. A wider connection is bound through a narrowing
// ConversionExpression, which the IR drops, so the operand is what would
// actually be emitted and therefore what the width check must measure.
static const Expression &gateTerminalVS(const Expression &term) {
  const Expression *inner = &term;
  for (;;) {
    if (inner->kind == ExpressionKind::Assignment) {
      inner = &inner->as<AssignmentExpression>().left();
    } else if (inner->kind == ExpressionKind::Conversion) {
      inner = &inner->as<ConversionExpression>().operand();
    } else {
      return *inner;
    }
  }
}

void VerySmol::handle(const PrimitiveInstanceSymbol &primitive) {
  auto op = basicGateOpVS(primitive.primitiveType);
  if (!op) {
    LOG(Warn) << "gate primitives are unsupported" << std::endl;
    throw UnsupportedExceptionVS(primitive.primitiveType.name, sm,
                                 primitive.location);
  }
  if (primitive.getDelay()) {
    // same reason continuous-assign delay is refused: the `assign` block has
    // no timing slot
    throw UnsupportedExceptionVS("gate delay", sm, primitive.location);
  }
  auto [strength0, strength1] = primitive.getDriveStrength();
  if (strength0 || strength1) {
    // strengths only matter when they arbitrate between drivers
    throw UnsupportedExceptionVS("gate drive strength", sm,
                                 primitive.location);
  }

  auto conns = primitive.getPortConnections();
  if (conns.size() < 2) {
    // slang leaves the span empty when it has diagnosed the terminal list, and
    // sv2vs suppresses elaboration diagnostics: refuse rather than index it
    throw UnsupportedExceptionVS("gate with fewer than two terminals", sm,
                                 primitive.location);
  }
  bool nInput = primitive.primitiveType.primitiveKind == PrimitiveSymbol::NInput;
  auto outputs = nInput ? conns.subspan(0, 1) : conns.subspan(0, conns.size() - 1);
  auto inputs = nInput ? conns.subspan(1) : conns.subspan(conns.size() - 1);

  if (!primitive.arrayPath.empty() && outputs.size() > 1) {
    // In an array, slang reads `buf b[1:0] (n1, n2, d)` as two 3-terminal bufs
    // each driving both n1 and n2, where the array-of-instances rule (LRM 28.6)
    // makes it two 2-terminal bufs, one per output. A single-output gate array
    // is fine: a terminal wider than the one-bit port is sliced per element,
    // and one that is not is shared by every element, a repeated driver caught
    // below.
    throw UnsupportedExceptionVS("array of multi-output gate primitives", sm,
                                 primitive.location);
  }

  loopvars_t emptyLoopVars;

  // The fold, built once: `buf b (o1, o2, in)` is two assigns over one input.
  std::ostringstream rhs;
  for (auto *input : inputs) {
    auto &term = gateTerminalVS(*input);
    if (!term.type->isIntegral() || term.type->getBitWidth() != 1) {
      throw UnsupportedExceptionVS("gate terminal wider than one bit", sm,
                                   term.sourceRange.start());
    }
    if (StatementVisitor::hasUserCalls(term)) {
      // the always_comb promotion a called function needs has nowhere to hoist
      // the expansions to here, the gate's own terminals not being statements
      throw UnsupportedExceptionVS("function call in a gate terminal", sm,
                                   term.sourceRange.start());
    }
  }
  for (int i = 0; i < op->inversions; ++i) {
    rhs << "( ~ ";
  }
  size_t closers = 0;
  for (size_t i = 0; i < inputs.size(); ++i) {
    if (i + 1 < inputs.size()) {
      rhs << "( " << op->fold << ' ';
      ++closers;
    }
    ExpressionVisitor visitorIn(sm, compilation, rhs, scope, emptyLoopVars);
    // a gate terminal is its own self-determined subtree, like an assign RHS
    visitorIn.markInertCasts(*inputs[i]);
    visitorIn.visit(*inputs[i]);
  }
  for (size_t i = 0; i < closers; ++i) {
    rhs << ") ";
  }
  for (int i = 0; i < op->inversions; ++i) {
    rhs << ") ";
  }

  // Each output is its own continuous assign, and so its own driver of the net
  // it names: two gates on one net stays the refusal it is for two `assign`s.
  for (auto *output : outputs) {
    auto &term = gateTerminalVS(*output);
    if (!term.type->isIntegral() || term.type->getBitWidth() != 1) {
      throw UnsupportedExceptionVS("gate terminal wider than one bit", sm,
                                   term.sourceRange.start());
    }
    switch (term.kind) {
    case ExpressionKind::NamedValue:
    case ExpressionKind::HierarchicalValue:
    case ExpressionKind::RangeSelect:
    case ExpressionKind::ElementSelect:
    case ExpressionKind::Concatenation:
      break;
    default:
      throw UnsupportedExceptionVS(expressionNameVS(term) +
                                       " as a gate terminal",
                                   sm, term.sourceRange.start());
    }
    std::ostringstream lhs;
    ExpressionVisitor visitorOut(sm, compilation, lhs, scope, emptyLoopVars);
    if (visitorOut.isDynamicUnpackedWrite(term)) {
      // would need the guarded per-element expansion, which has no
      // single-expression form for the assign target
      throw UnsupportedExceptionVS(
          "dynamic unpacked-array index in a gate terminal", sm,
          term.sourceRange.start());
    }
    visitorOut.recordDriver(term);
    mergeDrivers(visitorOut.drivers, blocks.size());
    visitorOut.markInertCasts(term);
    // a gate output terminal is an assignment target, not a value
    visitorOut.lvalueContext = true;
    visitorOut.visit(term);

    std::ostringstream head;
    head << "( block " << label++ << " ( assign ";
    emitAssignBlock(head.str(), lhs.str(), rhs.str() + ") ) ");
  }
}
