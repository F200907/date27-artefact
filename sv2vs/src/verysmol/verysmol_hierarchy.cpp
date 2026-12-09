// VerySmol: the module/instance walk. Buffers emitted blocks, computes IR
// widths from slang types, descends into instances and instance arrays, and
// classifies the top module's inputs as free variables.
#include "verysmol.hpp"
#include "../logger.hpp"
#include "exceptions.hpp"
#include "expression_visitor.hpp"
#include "slang/ast/Compilation.h"
#include "slang/ast/Expression.h"
#include "slang/ast/Symbol.h"
#include "slang/ast/symbols/PortSymbols.h"
#include "slang/text/SourceManager.h"
#include "types.hpp"
#include "verysmol_internal.hpp"
#include <algorithm>
#include <ostream>
#include <set>
#include <sstream>
#include <unordered_set>

VerySmol::VerySmol(slang::SourceManager &sm, Compilation &compilation,
                   std::ostream &out)
    : sm(sm), compilation(compilation), out(out) {}

void VerySmol::emitBlock(std::string text) {
  blocks.push_back((pending_block_t){std::move(text), "", ""});
}

void VerySmol::emitAssignBlock(std::string head, std::string lhs,
                               std::string tail) {
  blocks.push_back(
      (pending_block_t){std::move(head), std::move(lhs), std::move(tail)});
}

void VerySmol::mergeDrivers(const std::vector<driver_t> &blockDrivers,
                            size_t block) {
  // One block, one physical driver per name and range, however many times it
  // writes it (an if/else writing the same name in both arms). Deduplicating
  // within the block and not against earlier ones is the whole distinction:
  // two blocks writing the same range are two drivers to resolve.
  std::vector<driver_t> unique;
  for (auto &d : blockDrivers) {
    if (std::find_if(unique.begin(), unique.end(), [&](const driver_t &p) {
          return p.name == d.name && p.wholeTarget == d.wholeTarget &&
                 p.lo == d.lo && p.hi == d.hi;
        }) == unique.end()) {
      unique.push_back(d);
    }
  }
  // A block naming several nets at once is a concatenation target: no single
  // name in its lhs to rename, so none of them is renameable.
  size_t site = unique.size() == 1 ? block : NO_BLOCK;
  for (auto &d : unique) {
    auto [it, inserted] = drivers.try_emplace(d.name);
    if (inserted) {
      driverOrder.push_back(d.name);
    }
    it->second.push_back((net_driver_t){d, site});
  }
}

// Width of one packed type for the declared-variables trailer: 1 for a scalar,
// the bit width otherwise. A `( declared v[N] )` says how many bits v has, so a
// packed array is declared by its storage and not by its range: for
// `logic [3:0][3:0] v` that is 16. The selects are what carry the range --
// selectSpanVS translates every index into a position in this count, scaling an
// index into a non-innermost dimension to the bits that element occupies.
int packedWidthVS(const Type &canonical) {
  if (!canonical.isArray()) {
    return 1;
  }
  return (int)canonical.getBitWidth();
}

// The IR is four-state throughout, so a two-state declaration has no faithful
// width: `bit x` that reads x would read 0.
static std::string twoStateTypeMessage(const Type &type) {
  return "two-state type '" + type.toString() + "' (the IR is four-state)";
}

// width for the declared-variables trailer, in bits; throws for types the IR
// cannot represent
int typeWidthVS(const Type &type, slang::SourceManager &sm,
                slang::SourceLocation location) {
  auto &canonical = type.getCanonicalType();
  switch (canonical.kind) {
  case SymbolKind::PackedArrayType:
  case SymbolKind::ScalarType: {
    if (!canonical.isFourState()) {
      throw UnsupportedExceptionVS(twoStateTypeMessage(canonical), sm,
                                   location);
    }
    return packedWidthVS(canonical);
  }
  case SymbolKind::PredefinedIntegerType: {
    auto &intType = canonical.as<PredefinedIntegerType>();
    switch (intType.integerKind) {
    case PredefinedIntegerType::Integer:
      return 32;
    case PredefinedIntegerType::Time:
      return 64;
    default:
      throw UnsupportedExceptionVS(twoStateTypeMessage(intType), sm, location);
    }
  }
  default:
    throw UnsupportedExceptionVS("type '" + canonical.toString() +
                                     "' has no IR representation",
                                 sm, location);
  }
}

// Whether a variable is module-level state rather than a block-local. Both
// reach handle(VariableSymbol), since slang nests a block's
// StatementBlockSymbol under the enclosing InstanceBody. A block-local's
// initializer is already lowered to `( := v e )` at its declaration site
// (StatementVisitor::visitVariableDeclaration), so pinning it here too would
// apply it twice (golden/timing.vs guards this). VariableLifetime cannot tell
// the cases apart: a module's default lifetime is static too.
bool isModuleLevelVS(const Symbol &sym) {
  const Scope *parent = sym.getParentScope();
  if (!parent) {
    return false;
  }
  auto kind = parent->asSymbol().kind;
  return kind == SymbolKind::InstanceBody || kind == SymbolKind::GenerateBlock;
}

// The IR spelling of an initializer's value: constantLiteralVS, after dropping
// the sign. SVInt prints a negative signed constant as `-8'sb10`, and the IR
// grammar's `value` has no place for a leading sign; at equal width the
// two's-complement bit pattern is unchanged.
std::string initLiteralVS(const slang::ConstantValue &value,
                          slang::SourceManager &sm,
                          slang::SourceLocation location) {
  if (!value.isInteger()) {
    // nothing to unsign; constantLiteralVS owns the throw and its message
    return constantLiteralVS(value, sm, location);
  }
  slang::SVInt bits = value.integer();
  bits.setSigned(false);
  return constantLiteralVS(slang::ConstantValue(bits), sm, location);
}

void VerySmol::handle(const InstanceSymbol &instance) {
  // The top module is the only instance entered with an empty scope, so its
  // input ports are the design's free inputs. Captured before ScopePushVS.
  bool isTop = scope.empty();
  // The naming generalises the way a multi-dimensional unpacked array's does:
  // one arrayElemNameVS segment per dimension, `u.<i>.<j>`. The port slicing
  // does not, and the per-element slicing is slang's: the connections it
  // hands back for a nested array stride by the outer dimension's count rather
  // than the inner one's, so `leaf u [2:0][1:0] (x)` on a six-bit `x` reaches
  // positions 0,1,3,4,6,7.
  if (instance.arrayPath.size() > 1) {
    LOG(Warn) << "multi-dimensional arrays of modules are unsupported"
              << std::endl;
    throw UnsupportedExceptionVS(
        "multi-dimensional instance array '" +
            std::string(instance.getArrayName()) +
            "' (per-element port slicing is unsound for nested arrays)",
        sm, instance.location);
  }
  // an escaped instance name (`\$I178`) reaches slang verbatim and would make
  // every name under it unparseable; check it once, here.
  checkIdSegmentVS(instance.arrayPath.empty() ? instance.name
                                              : instance.getArrayName(),
                   sm, instance.location);
  // Every source scope that can hold two same-named declarations contributes a
  // distinguishing segment, so an instance-vs-instance collision should be
  // unreachable; the claim stays armed because a name collision is invisible in
  // structurally valid IR. It also catches the reachable cross-kind case: an
  // instance and a subroutine frame both claiming `<scope>.f`.
  claimName(scopePrefixVS(scope) + instanceNameVS(instance), instance,
            instance.location);

  // Old-style bit-slice port lists (`module m(x[7:4], x[3:0]);`) and repeated
  // port names give several port entries the same internal symbol, and the
  // portmap is keyed by that symbol.
  {
    std::set<const Symbol *> internalSymbols;
    for (auto *port : instance.body.getPortList()) {
      auto *portSym = port->as_if<PortSymbol>();
      if (!portSym || !portSym->internalSymbol) {
        continue;
      }
      if (!internalSymbols.insert(portSym->internalSymbol).second) {
        throw UnsupportedExceptionVS(
            "'" + std::string(portSym->internalSymbol->name) +
                "' is bound by more than one port entry (repeated or "
                "bit-sliced port)",
            sm, portSym->location);
      }
    }
  }

  // An output/inout connection whose internal symbol is a **variable** is one
  // driver of the net it names: the variable-to-net conversion is the driver,
  // and the always blocks writing the variable are not. Recorded here, in the
  // enclosing scope, before the instance's own portmap is pushed.
  //
  // A port whose internal symbol is a **net** registers nothing here. Its
  // drivers are the continuous assigns inside the instance, each of which
  // registers itself against this same connection through
  // ExpressionVisitor::pushDriver — so registering the connection too would
  // count one physical driver once per level of hierarchy, and a port two
  // levels down would be counted at neither.
  {
    loopvars_t emptyLoopVars;
    std::ostringstream sink;
    ExpressionVisitor portVisitor(sm, compilation, sink, scope,
                                  emptyLoopVars);
    for (auto *connection : instance.getPortConnections()) {
      auto *portSym = connection->port.as_if<PortSymbol>();
      if (!portSym || (portSym->direction != ArgumentDirection::Out &&
                       portSym->direction != ArgumentDirection::InOut)) {
        continue;
      }
      auto *target = connectionTargetVS(*connection);
      if (!target) {
        continue;
      }
      bool internalNet = portSym->internalSymbol &&
                         portSym->internalSymbol->kind == SymbolKind::Net;
      // LRM 1800-2023 11.8.3: the value leaving the port is extended to the net
      // it drives with the port's own signedness. Invariant 3 resolves the port
      // to that net's name, so what the IR holds is whatever writes the port
      // anywhere in the instance body: there is no one expression here to
      // materialize the extension into, and the encoder's zero-extension would
      // answer for it. The narrowing direction is the truncation an assignment
      // does anyway.
      auto &portType = portSym->getType();
      if (portType.isIntegral() && target->type->isIntegral() &&
          portType.isSigned() &&
          target->type->getBitWidth() > portType.getBitWidth()) {
        throw UnsupportedExceptionVS(
            "sign-extending width conversion at an output port", sm,
            connection->port.location);
      }
      if (!internalNet) {
        portVisitor.recordDriver(*target);
      }
    }
    mergeDrivers(portVisitor.drivers);
  }

  ScopePushVS pushed(scope, instance);
  visitDefault(instance.body);

  // Now the whole body has been visited, `drivers` is complete, and `scope` is
  // still [top] (pushed is alive): reclassify the top module's input ports.
  if (isTop) {
    classifyTopInputs(instance);
  }
}

// Moves the top module's `input` ports (and any never-driven `inout`) from
// declared_variables to input_variables. Only the top qualifies: a connected
// submodule port is resolved away by the portmap before it
// reaches declared_variables. `input` is always free; `inout` is free only
// when the drivers map shows nothing drives it.
void VerySmol::classifyTopInputs(const InstanceSymbol &top) {
  // flat names promoted to inputs, so declared can be pruned in one pass; the
  // key is the same flat name the drivers map and every trailer entry use
  std::unordered_set<std::string> moved;
  for (auto *port : top.body.getPortList()) {
    auto *portSym = port->as_if<PortSymbol>();
    if (!portSym || !portSym->internalSymbol) {
      continue;
    }
    if (portSym->direction != ArgumentDirection::In &&
        portSym->direction != ArgumentDirection::InOut) {
      continue;
    }
    auto *value = portSym->internalSymbol->as_if<ValueSymbol>();
    if (!value) {
      continue;
    }
    auto entries = valueEntries(*value);

    if (portSym->direction == ArgumentDirection::InOut) {
      bool driven = false;
      for (auto &e : entries) {
        if (drivers.contains(scopePrefixVS(e.scope) + e.name)) {
          driven = true;
          break;
        }
      }
      if (driven) {
        continue; // a driven inout is ordinary output-like state
      }
    }

    for (auto &e : entries) {
      moved.insert(scopePrefixVS(e.scope) + e.name);
    }
    input_variables.insert(input_variables.end(), entries.begin(),
                           entries.end());
  }

  // disjoint trailers: a promoted port lives only in `inputs`, so drop the
  // entries declareValue already emitted for it
  std::erase_if(declared_variables, [&](const variable_t &d) {
    return moved.contains(scopePrefixVS(d.scope) + d.name);
  });
  // ...and its initial value with it. Should be unreachable, but sv2vs
  // suppresses elaboration diagnostics, and an init on a free input is inert:
  // a free input is unconstrained in every step.
  std::erase_if(initial_values, [&](const initial_t &i) {
    return moved.contains(scopePrefixVS(i.var.scope) + i.var.name);
  });
}

void VerySmol::handle(const InstanceArraySymbol &instanceArray) {
  // scalarized: each element is a plain instance under scope <array>.<index>;
  // slang has already sliced the array's port connections per element.
  visitDefault(instanceArray);
}
