// The leaf spellings the emitter shares: operator tokens, elaboration-time
// constants and the one binary literal every folded value goes out as.
#include "expression_visitor.hpp"

#include "exceptions.hpp"
#include "expr_emit_internal.hpp"
#include "slang/ast/expressions/OperatorExpressions.h"
#include "slang/ast/symbols/ParameterSymbols.h"
#include "slang/ast/types/AllTypes.h"
#include "slang/numeric/SVInt.h"
#include "slang/text/SourceManager.h"
#include "types.hpp"
#include <optional>
#include <regex>
#include <string>

ExpressionVisitor::ExpressionVisitor(slang::SourceManager &sm,
                                     Compilation &compilation,
                                     std::ostream &out, scope_t &scope,
                                     loopvars_t &loopVariables)
    : sm(sm), compilation(compilation), out(out), loopVariables(loopVariables),
      scope(scope) {}

// The three symbol kinds that are elaboration-time constants: they have no
// run-time existence in the IR (nothing ever declares them), so every
// reference path must fold them to a value rather than emit a name.
bool isElaborationConstantVS(const Symbol &symbol) {
  return symbol.kind == SymbolKind::Parameter ||
         symbol.kind == SymbolKind::Specparam ||
         symbol.kind == SymbolKind::EnumValue;
}

// Read the already-elaborated symbol's value directly, not via
// Expression::eval: slang's HierarchicalValue eval path refuses to fold unless
// AllowHierarchicalConst is set, but these kinds are always constant. Caller
// must have checked isElaborationConstantVS.
const slang::ConstantValue &
elaborationConstantOfVS(const Symbol &symbol, slang::SourceRange range) {
  if (symbol.kind == SymbolKind::Parameter) {
    return symbol.as<ParameterSymbol>().getValue(range);
  }
  if (symbol.kind == SymbolKind::Specparam) {
    return symbol.as<SpecparamSymbol>().getValue(range);
  }
  return symbol.as<EnumValueSymbol>().getValue(range);
}

// Token for a binary op emitted as `( <token> <lhs> <rhs> )`. Special cases
// (xnor, power, signed `>>>`) and ops with no IR form return nullptr for the
// caller to handle or throw. No `default:`, so -Wswitch catches new kinds.
const char *binaryOpToken(BinaryOperator op) {
  switch (op) {
  case BinaryOperator::Add:                  return "+";
  case BinaryOperator::Subtract:             return "-";
  case BinaryOperator::Multiply:             return "*";
  case BinaryOperator::Divide:               return "/";
  case BinaryOperator::Mod:                  return "%";
  case BinaryOperator::BinaryAnd:            return "&";
  case BinaryOperator::BinaryOr:             return "|";
  case BinaryOperator::BinaryXor:            return "^";
  case BinaryOperator::Equality:             return "==";
  case BinaryOperator::Inequality:           return "!=";
  case BinaryOperator::CaseEquality:         return "===";
  case BinaryOperator::CaseInequality:       return "!==";
  case BinaryOperator::GreaterThanEqual:     return ">=";
  case BinaryOperator::GreaterThan:          return ">";
  case BinaryOperator::LessThanEqual:        return "<=";
  case BinaryOperator::LessThan:             return "<";
  case BinaryOperator::LogicalAnd:           return "&&";
  case BinaryOperator::LogicalOr:            return "||";
  case BinaryOperator::LogicalShiftLeft:     return "<<";
  case BinaryOperator::LogicalShiftRight:    return ">>";
  case BinaryOperator::ArithmeticShiftLeft:  return "<<"; // <<< fills with 0 like <<
  case BinaryOperator::ArithmeticShiftRight: return ">>"; // signed case rejected by caller
  case BinaryOperator::Power:                return "**";
  case BinaryOperator::BinaryXnor:           // lowered by caller
  case BinaryOperator::LogicalImplication:
  case BinaryOperator::LogicalEquivalence:
  case BinaryOperator::WildcardEquality:
  case BinaryOperator::WildcardInequality:
    return nullptr;
  }
  return nullptr;
}

// The five operators binaryOpToken has no token for, named as the source
// spells them. `~^` never reaches it (the caller lowers it), so it is here only
// to keep the table exhaustive.
const char *binaryOpNameVS(BinaryOperator op) {
  switch (op) {
  case BinaryOperator::BinaryXnor:          return "`~^`";
  case BinaryOperator::LogicalImplication:  return "`->`";
  case BinaryOperator::LogicalEquivalence:  return "`<->`";
  case BinaryOperator::WildcardEquality:    return "`==?`";
  case BinaryOperator::WildcardInequality:  return "`!=?`";
  default:                                  return "binary operator";
  }
}

// The signed reading of the seven heads whose answer depends on it: the same
// token with an `s` suffix, chosen from slang's
// propagated operand types per LRM 1800-2023 11.8.1, which makes signedness a
// property of the operation. Returns nullptr for an op with no signed reading.
const char *signedBinaryOpTokenVS(BinaryOperator op) {
  switch (op) {
  case BinaryOperator::Divide:               return "/s";
  case BinaryOperator::Mod:                  return "%s";
  case BinaryOperator::GreaterThanEqual:     return ">=s";
  case BinaryOperator::GreaterThan:          return ">s";
  case BinaryOperator::LessThanEqual:        return "<=s";
  case BinaryOperator::LessThan:             return "<s";
  case BinaryOperator::ArithmeticShiftRight: return ">>s"; // Verilog's `>>>`
  default:                                   return nullptr;
  }
}

// The IR token for unary operators emitted as `( <token> <operand> )`. The
// remaining kinds (plus, negated reductions, inc/dec) return nullptr for the
// caller to handle explicitly. No `default:`, so -Wswitch catches new kinds.
const char *unaryOpToken(UnaryOperator op) {
  switch (op) {
  case UnaryOperator::Minus:         return "-";
  case UnaryOperator::BitwiseNot:    return "~";
  case UnaryOperator::BitwiseAnd:    return "u&";
  case UnaryOperator::BitwiseOr:     return "u|";
  case UnaryOperator::BitwiseXor:    return "u^";
  case UnaryOperator::LogicalNot:    return "!";
  case UnaryOperator::Plus:          // no-op, handled by caller
  case UnaryOperator::BitwiseNand:   // negated reductions, lowered by caller
  case UnaryOperator::BitwiseNor:
  case UnaryOperator::BitwiseXnor:
  case UnaryOperator::Preincrement:  // inc/dec rejected by caller
  case UnaryOperator::Predecrement:
  case UnaryOperator::Postincrement:
  case UnaryOperator::Postdecrement:
    return nullptr;
  }
  return nullptr;
}

// The sole spelling of a folded constant in the IR: a binary literal, or
// nullopt where the value has no form the grammar's `value` production can
// carry. The trailing separator is the caller's job.
std::optional<std::string>
tryConstantLiteralVS(const slang::ConstantValue &value) {
  if (!value.isInteger()) {
    return std::nullopt;
  }
  std::string literal = value.integer().toString(slang::LiteralBase::Binary);
  // the grammar's `value` production is `\d+'s?b[01xzXZ]+`, whose bits are
  // unsigned, so slang's sign-magnitude spelling of a negative constant
  // (`-6'sb111`) does not render here, and neither does its scientific-notation
  // fallback for astronomically wide constants
  static const std::regex literalRe(R"(^\d+'s?b[01xzXZ]+$)");
  if (std::regex_match(literal, literalRe)) {
    return literal;
  }
  // A negative value has the same bits either way: re-spell it as its two's
  // complement at its own width, which the grammar can carry. Keeping the `s`
  // marker makes the encoder sign-extend this literal when it widens one,
  // rather than read `-1` as a large positive number. A constant with no binary
  // spelling at all still refuses.
  if (!literal.empty() && literal.front() == '-' && !value.integer().hasUnknown()) {
    slang::SVInt bits = value.integer();
    bits.setSigned(false);
    std::string twos = bits.toString(slang::LiteralBase::Binary);
    auto tick = twos.find('\'');
    if (tick != std::string::npos && std::regex_match(twos, literalRe)) {
      // `<w>'b...` -> `<w>'sb...`; slang never prints the `s` for an
      // unsigned SVInt
      twos.insert(tick + 1, "s");
      return twos;
    }
  }
  return std::nullopt;
}

// The same spelling as a demand: shared by the plain/hierarchical reference
// paths and the ( init ) trailer, which have no second way to emit the bits
// and so refuse rather than reformat.
std::string constantLiteralVS(const slang::ConstantValue &value,
                              slang::SourceManager &sm,
                              slang::SourceLocation location) {
  if (!value.isInteger()) {
    throw UnsupportedExceptionVS("non-integer elaboration-time constant", sm,
                                 location);
  }
  auto literal = tryConstantLiteralVS(value);
  if (!literal) {
    throw UnsupportedExceptionVS(
        "constant '" +
            value.integer().toString(slang::LiteralBase::Binary) +
            "' cannot be represented in the IR",
        sm, location);
  }
  return *literal;
}

void ExpressionVisitor::emitConstant(const slang::ConstantValue &value,
                                     slang::SourceLocation location) {
  out << constantLiteralVS(value, sm, location) << ' ';
}

void ExpressionVisitor::emitUnknownValue(const Type &type) {
  auto &canonical = type.getCanonicalType();
  // the same count `( declared v[N] )` carries (packedWidthVS), so an x fills
  // the variable it stands in for: a packed multi-dimensional array holds its
  // whole storage, not its outer range's worth of elements
  uint32_t width = canonical.isArray() ? canonical.getBitWidth() : 1;
  out << width << "'b";
  for (uint32_t i = 0; i < width; ++i) {
    out << 'x';
  }
  out << ' ';
}
