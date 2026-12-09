// ExpressionVisitor: turns slang symbols and expressions into the flat, dotted
// IR names (and folded constant values) the rest of the pipeline refers to.
// Naming-contract invariants (docs/naming-contract.md) live here and in
// types.hpp.
#include "expression_visitor.hpp"

#include "exceptions.hpp"
#include "slang/ast/ASTContext.h"
#include "slang/ast/EvalContext.h"
#include "slang/ast/Expression.h"
#include "slang/ast/expressions/AssignmentExpressions.h"
#include "slang/ast/expressions/MiscExpressions.h"
#include "slang/ast/symbols/CompilationUnitSymbols.h"
#include "slang/ast/symbols/InstanceSymbols.h"
#include "slang/ast/symbols/PortSymbols.h"
#include "slang/ast/symbols/SubroutineSymbols.h"
#include "slang/numeric/SVInt.h"
#include "slang/text/SourceManager.h"
#include "types.hpp"
#include <algorithm>
#include <optional>
#include <string>
#include <vector>

const Expression *connectionTargetVS(const PortConnection &conn) {
  auto *expr = conn.getExpression();
  if (!expr) {
    return nullptr;
  }
  auto *assgn = expr->as_if<AssignmentExpression>();
  return assgn ? &assgn->left() : expr;
}

const Symbol *referencedSymbolVS(const Expression &expr) {
  if (auto *named = expr.as_if<NamedValueExpression>()) {
    return &named->symbol;
  }
  if (auto *hier = expr.as_if<HierarchicalValueExpression>()) {
    return &hier->symbol;
  }
  return nullptr;
}

std::optional<port_resolution_t> portResolutionVS(const Symbol &symbol) {
  const Scope *parentScope = symbol.getParentScope();
  if (!parentScope) {
    return std::nullopt;
  }
  auto &parentSym = parentScope->asSymbol();
  if (parentSym.kind != SymbolKind::InstanceBody) {
    return std::nullopt;
  }
  auto *inst = parentSym.as<InstanceBodySymbol>().parentInstance;
  if (!inst) {
    return std::nullopt;
  }
  for (auto *connection : inst->getPortConnections()) {
    auto *portSym = connection->port.as_if<PortSymbol>();
    if (!portSym || portSym->internalSymbol != &symbol) {
      continue;
    }
    // an unconnected port (`sub u(.a())`) has no target; its internal symbol
    // stays a name of its own instance, declared and referenced there
    if (auto *target = connectionTargetVS(*connection)) {
      return port_resolution_t{target, inst};
    }
  }
  return std::nullopt;
}

// The scope vector `s` would have been named under, rebuilt from the symbol's
// own parent chain rather than from the visitor's live one, so it answers the
// same for a scope the traversal is nowhere near -- what a hierarchical
// reference and a cross-instance call both need.
//
// Every scope kind that contributes a name segment appears: instances and
// instantiated generate blocks and a subroutine frame. A
// GenerateBlockArraySymbol contributes nothing of its own, and
// neither does a statement block.
scope_t enclosingScopeVS(const Scope *s) {
  scope_t chain;
  while (s) {
    auto &sym = s->asSymbol();
    switch (sym.kind) {
    case SymbolKind::InstanceBody: {
      // the only segment not named by its own scope symbol: the body's name
      // is the module's, the instance's is the one flat names carry
      auto *inst = sym.as<InstanceBodySymbol>().parentInstance;
      if (!inst) {
        s = nullptr;
        continue;
      }
      chain.push_back(inst);
      s = inst->getParentScope();
      continue;
    }
    case SymbolKind::GenerateBlock:
    case SymbolKind::Subroutine:
      chain.push_back(&sym);
      break;
    case SymbolKind::Root:
    case SymbolKind::CompilationUnit:
      s = nullptr;
      continue;
    default:
      break;
    }
    s = sym.getParentScope();
  }
  std::reverse(chain.begin(), chain.end());
  return chain;
}

// Rebuilds the mangled flat name prefix from the symbol's own position in the
// hierarchy: the join scopePrefixVS makes over the live scope vector, taken
// over the chain enclosingScopeVS reconstructs.
//
// Only ever asked about a symbol portResolutionVS has already declined: a
// connected port's internal symbol has no name of its own in the IR.
std::string hierarchicalPrefixVS(const Scope *s) {
  return scopePrefixVS(enclosingScopeVS(s));
}

// A plain value's flat name, and the only spelling of one:
// it is the declaration that fixes the name, so both a plain and a hierarchical
// reference reproduce it from the symbol's own parent chain rather than from
// the live scope vector -- a reference from inside a generate block to a
// variable declared outside it must not pick that segment up.
std::string declaredNameVS(const Symbol &symbol) {
  return hierarchicalPrefixVS(symbol.getParentScope()) +
         std::string(symbol.name);
}

// A subroutine's frame, as a name: module-level state
// `<declaring scope>.<sub>.<var>`. Built from the subroutine's own parent
// chain, so a call from another instance (`other_inst.t()`) still reaches the
// frame VerySmol::handle(SubroutineSymbol) declared under the body's own scope.
// Never spell this with the visitor's live scope vector, which is the calling
// scope.
std::string subroutineVarNameVS(const SubroutineSymbol &sub,
                                std::string_view var) {
  return hierarchicalPrefixVS(sub.getParentScope()) +
         functionVarSuffixVS(sub.name, var);
}

// The scope one level out from `inst`: the connections were written where the
// instance was instantiated, not inside it.
ConnectionScopeVS::ConnectionScopeVS(scope_t &scope, const InstanceSymbol &inst)
    : scope(scope), saved(enclosingScopeVS(inst.getParentScope())) {
  std::swap(this->scope, saved);
}

std::optional<std::string> ExpressionVisitor::flatName(const Expression &expr) {
  auto *symbol = referencedSymbolVS(expr);
  if (!symbol) {
    return std::nullopt;
  }
  if (auto res = portResolutionVS(*symbol)) {
    // the connection expression was written at the instantiation site; resolve
    // it there so the name matches its declaration. A connection
    // with no flat name of its own (`sub u(.a(x[2]))`, a concat) comes back
    // nullopt, which the callers read as "no single name to attribute"
    ConnectionScopeVS at(scope, *res->inst);
    return flatName(*res->conn);
  }
  return declaredNameVS(*symbol);
}

const SubroutineSymbol *
ExpressionVisitor::enclosingSubroutine(const Symbol &symbol) {
  const Scope *s = symbol.getParentScope();
  while (s) {
    auto &sym = s->asSymbol();
    if (sym.kind == SymbolKind::Subroutine) {
      return &sym.as<SubroutineSymbol>();
    }
    if (sym.kind == SymbolKind::InstanceBody || sym.kind == SymbolKind::Root ||
        sym.kind == SymbolKind::CompilationUnit) {
      return nullptr;
    }
    s = sym.getParentScope();
  }
  return nullptr;
}

slang::ConstantValue evalAtElaborationVS(const Expression &expr,
                                         Compilation &compilation) {
  EvalContext ctx(ASTContext(compilation.getRoot(), LookupLocation::max));
  return expr.eval(ctx);
}

slang::ConstantValue
ExpressionVisitor::evalAtElaboration(const Expression &expr) {
  return evalAtElaborationVS(expr, compilation);
}

// evalAtElaboration plus the loop variables of the iteration being unrolled. A
// genvar is already an elaboration-time constant, but a procedural `for`
// variable is not, so `k + 1` in an unrolled body evaluates only if the
// unroller's own binding is supplied. Only positions the IR requires to be
// literal ask for this, so every other fold keeps its structure.
slang::ConstantValue
ExpressionVisitor::evalWithLoopVars(const Expression &expr) {
  if (loopVariables.empty()) {
    return evalAtElaboration(expr);
  }
  EvalContext ctx(ASTContext(compilation.getRoot(), LookupLocation::max));
  ctx.pushEmptyFrame();
  for (auto &[symbol, value] : loopVariables) {
    ctx.createLocal(symbol, slang::ConstantValue(value));
  }
  return expr.eval(ctx);
}

// A select index as a number, folded exactly as far as the emitter folds the
// bound it emits: the driver analysis and the emitter must agree on which bits
// a select names, so both ask here and both translate through selectSpanVS.
std::optional<int64_t>
ExpressionVisitor::foldSelectPosition(const Expression &expr) {
  auto value = evalWithLoopVars(expr);
  if (value.isInteger() && !value.integer().hasUnknown()) {
    return value.integer().as<int64_t>();
  }
  return std::nullopt;
}

std::optional<int64_t>
ExpressionVisitor::tryEvalConstant(const Expression &expr) {
  if (auto *named = expr.as_if<NamedValueExpression>()) {
    auto it = loopVariables.find(&named->symbol);
    if (it != loopVariables.end()) {
      return it->second.as<int64_t>();
    }
  }
  auto value = evalAtElaboration(expr);
  if (value.isInteger() && !value.integer().hasUnknown()) {
    return value.integer().as<int64_t>();
  }
  return std::nullopt;
}
