// VerySmol: declarations. Generate blocks, the variable entries a symbol
// expands to, flat-name collision detection, and module-level initializers.
#include "verysmol.hpp"
#include "exceptions.hpp"
#include "expression_visitor.hpp"
#include "slang/ast/Compilation.h"
#include "slang/ast/Expression.h"
#include "slang/ast/Symbol.h"
#include "slang/ast/symbols/PortSymbols.h"
#include "slang/text/SourceManager.h"
#include "types.hpp"
#include "verysmol_internal.hpp"
#include <limits>
#include <string>
#include <vector>

void VerySmol::handle(const GenerateBlockSymbol &block) {
  // slang keeps a generate-if's untaken branch in the AST, flagged
  // uninstantiated; skip it or it emits a phantom second driver.
  if (block.isUninstantiated) {
    return;
  }
  // the block contributes a name segment, validated once
  // here before anything under it is named: an escaped label (`\gen[0]`) or a
  // negative genvar would make a name the grammar's `id` cannot spell
  if (const slang::SVInt *index = block.getArrayIndex()) {
    auto &array = block.getParentScope()
                      ->asSymbol()
                      .as<GenerateBlockArraySymbol>();
    checkIdSegmentVS(array.getExternalName(), sm, block.location);
    auto value = index->as<int32_t>();
    if (!value || *value < 0) {
      throw UnsupportedExceptionVS(
          "generate loop iteration index '" + index->toString() +
              "' has no IR name (negative or too wide)",
          sm, block.location);
    }
  } else {
    checkIdSegmentVS(block.getExternalName(), sm, block.location);
  }
  ScopePushVS pushed(scope, block);
  visitDefault(block);
}

// The IR knows only names that hold a value, so nets and variables both reach a
// trailer through here. Unpacked arrays scalarize into one name per element.
// Scope is captured now so an entry mangles identically whether it lands in
// `declared` or in `inputs`.
//
// `base` is what the entries are named from: the symbol's own name for an
// ordinary declaration, and the `<fn>.<var>` frame suffix
// for a subroutine local. Everything the shape of a declaration can be refused
// for (element type, a negative index, too many elements) is therefore refused
// once, for both.
std::vector<variable_t> VerySmol::valueEntries(const ValueSymbol &sym,
                                               std::string_view base) {
  // validate the raw name once, at the sole place every declared and
  // referenced entry for this symbol is built from it
  checkIdSegmentVS(sym.name, sm, sym.location);
  auto &type = sym.getType();
  switch (type.kind) {
  case SymbolKind::FixedSizeUnpackedArrayType: {
    // scalarize memories: each element becomes its own variable
    // name.<i0>....<id-1>, one segment per dimension, row-major
    std::vector<slang::ConstantRange> dims;
    auto &elem = unpackedDimsVS(type, dims)->getCanonicalType();
    if (!elem.isFourState() ||
        (elem.kind != SymbolKind::ScalarType &&
         elem.kind != SymbolKind::PackedArrayType)) {
      throw UnsupportedExceptionVS(
          "unpacked array of '" + elem.toString() +
              "' (only four-state scalar and packed-vector elements have a "
              "scalarized form)",
          sm, sym.location);
    }
    int64_t total = 1;
    for (auto range : dims) {
      // a negative-indexed range (`reg x[-7:7]`) scalarizes to a `.-N` element
      // name, which the grammar's `id` cannot spell (no `.` on a bare index)
      if (range.lower() < 0) {
        throw UnsupportedExceptionVS("negative-indexed unpacked array/memory",
                                     sm, sym.location);
      }
      total *= (int64_t)range.width();
      // the element count is a product now, so it is the one thing about a
      // declaration that a second dimension can overflow
      if (total > std::numeric_limits<int32_t>::max()) {
        throw UnsupportedExceptionVS(
            "unpacked array with too many elements to scalarize", sm,
            sym.location);
      }
    }
    int width = packedWidthVS(elem);
    // the element names, and their row-major order, come from the one odometer,
    // shared with expandCall's x-reset of an automatic frame array
    std::vector<std::string> names;
    names.reserve((size_t)total);
    unpackedElemNamesVS(base, dims, names);
    std::vector<variable_t> entries;
    entries.reserve(names.size());
    for (auto &name : names) {
      entries.push_back((variable_t){std::move(name), scope, width});
    }
    return entries;
  }
  default:
    return {(variable_t){std::string(base), scope,
                         typeWidthVS(type, sm, sym.location)}};
  }
}

// What a claimant is called in a collision message. Only the kinds that can
// reach claimName need a word; the rest are values by elimination.
static std::string_view nameKindVS(const Symbol &sym) {
  switch (sym.kind) {
  case SymbolKind::Instance:
    return "module instance";
  case SymbolKind::Subroutine:
    return "subroutine frame";
  case SymbolKind::Net:
    return "net";
  default:
    return "variable";
  }
}

void VerySmol::claimName(const std::string &flat, const Symbol &sym,
                         slang::SourceLocation location) {
  auto [it, inserted] = flatNames.try_emplace(flat, &sym);
  if (!inserted && it->second != &sym) {
    // naming both claimants is what makes a cross-kind collision readable:
    // "module instance vs subroutine frame" is a shape slang lets through even
    // though LRM 3.13(e) forbids it
    throw UnsupportedExceptionVS(
        "'" + flat + "' is declared more than once (" +
            std::string(nameKindVS(*it->second)) + " vs " +
            std::string(nameKindVS(sym)) + ")",
        sm, location);
  }
}

void VerySmol::declareEntries(std::vector<variable_t> entries,
                              const Symbol &sym,
                              slang::SourceLocation location) {
  for (auto &entry : entries) {
    claimName(scopePrefixVS(entry.scope) + entry.name, sym, location);
  }
  declared_variables.insert(declared_variables.end(), entries.begin(),
                            entries.end());
}

void VerySmol::declareValue(const ValueSymbol &sym) {
  // A named statement block is the one source scope still contributing no
  // segment, so its locals are what reaches the collision throw today.
  declareEntries(valueEntries(sym), sym, sym.location);
}

// Flatten an unpacked assignment-pattern constant to one value per scalarized
// element, in valueEntries' row-major order.
//
// Unpacked arrays are stored reversed in memory (as slang's own element select
// does it): for `mem[1:0] = '{8'd1, 8'd2}` the leftmost pattern item is the
// highest index, so mem[1] is 1 and mem[0] is 2. That holds per dimension, so
// the nesting is the recursion.
static void
flattenUnpackedInitVS(const slang::ConstantValue &value,
                      const std::vector<slang::ConstantRange> &dims, size_t d,
                      std::vector<const slang::ConstantValue *> &leaves,
                      slang::SourceManager &sm, slang::SourceLocation location) {
  if (d == dims.size()) {
    leaves.push_back(&value);
    return;
  }
  if (!value.isUnpacked()) {
    // sv2vs suppresses elaboration diagnostics, so refuse rather than crash
    throw UnsupportedExceptionVS(
        "unpacked array initializer that is not an element list", sm, location);
  }
  auto elements = value.elements();
  if (elements.size() != (size_t)dims[d].width()) {
    throw UnsupportedExceptionVS(
        "unpacked array initializer of a different size than the array", sm,
        location);
  }
  slang::ConstantRange stored = dims[d].reverse();
  for (int32_t k = dims[d].lower(); k <= dims[d].upper(); ++k) {
    flattenUnpackedInitVS(elements[stored.translateIndex(k)], dims, d + 1,
                          leaves, sm, location);
  }
}

// The ANSI spelling `output reg bar = 0` hangs its `= 0` on the PortSymbol, not
// on the internal variable the port declares, so ValueSymbol::getInitializer()
// answers null for it; every other spelling puts it on the value symbol. LRM
// 23.2.2.4's default port value is a different construct: legal only on an
// input port, and slang reports one on a net port as DisallowedPortDefault
// before translation starts.
static const Expression *portDeclarationInitializerVS(const Symbol &internal) {
  const Scope *parentScope = internal.getParentScope();
  if (!parentScope) {
    return nullptr;
  }
  for (auto &member : parentScope->members()) {
    auto *port = member.as_if<PortSymbol>();
    if (port && port->internalSymbol == &internal && port->hasInitializer()) {
      return port->getInitializer();
    }
  }
  return nullptr;
}

// `logic a = 1'b1` fixes sigma_0(a) = 1'b1 (LRM 10.5: a
// static variable's declaration assignment runs before any initial/always
// procedure). A non-constant initializer is refused, not dropped, so it cannot
// silently start the variable at x. VariableSymbol, not ValueSymbol: a net's
// declaration assignment is an implicit continuous assign, and nets keep going
// through handle(NetSymbol).
void VerySmol::recordInitializer(const VariableSymbol &var) {
  if (!isModuleLevelVS(var)) {
    return;
  }
  const Expression *init = var.getInitializer();
  if (!init) {
    init = portDeclarationInitializerVS(var);
  }
  if (!init) {
    return;
  }

  auto value = evalAtElaborationVS(*init, compilation);
  if (value.bad()) {
    // distinct from constantLiteralVS's throw: this means no constant at all
    throw UnsupportedExceptionVS("non-constant declaration initializer", sm,
                                 var.location);
  }

  // one entry per name declareValue declared, so declared and init cannot
  // disagree about how a scalarized memory's elements are named
  auto entries = valueEntries(var);
  if (value.isUnpacked()) {
    std::vector<slang::ConstantRange> dims;
    unpackedDimsVS(var.getType(), dims);
    std::vector<const slang::ConstantValue *> leaves;
    flattenUnpackedInitVS(value, dims, 0, leaves, sm, var.location);
    if (leaves.size() != entries.size()) {
      throw UnsupportedExceptionVS(
          "unpacked array initializer of a different size than the array", sm,
          var.location);
    }
    for (size_t i = 0; i < entries.size(); ++i) {
      initial_values.push_back(
          (initial_t){entries[i], initLiteralVS(*leaves[i], sm, var.location)});
    }
    return;
  }

  if (entries.size() != 1) {
    // an unpacked array whose initializer did not fold to an element list;
    // sv2vs suppresses elaboration diagnostics, so refuse rather than crash
    throw UnsupportedExceptionVS(
        "unpacked array initializer that is not an element list", sm,
        var.location);
  }
  initial_values.push_back(
      (initial_t){entries[0], initLiteralVS(value, sm, var.location)});
}

void VerySmol::handle(const NetSymbol &net) {
  // the IR models a net as a plain name holding one value; net kinds whose
  // meaning is multi-driver resolution (wand/wor/tri0/tri1/...), charge storage
  // (trireg), or a constant supply have no such form
  switch (net.netType.netKind) {
  case NetType::Wire:
  case NetType::Tri:   // per LRM identical to wire
  case NetType::UWire: // wire that forbids multiple drivers
  // wand/wor resolve their drivers by a bitwise fold, which the merge of x and
  // z leaves intact: resolveMultiDrivers emits it. tri0/tri1/trireg/supply* all
  // turn on `z` yielding to a driven value, which the merge does not keep.
  case NetType::WAnd:
  case NetType::WOr:
    break;
  default:
    throw UnsupportedExceptionVS(net.netType.name, sm, net.location);
  }

  if (net.getDelay()) {
    throw UnsupportedExceptionVS("net delay", sm, net.location);
  }
  auto [strength0, strength1] = net.getDriveStrength();
  if (strength0 || strength1) {
    // strengths only matter when they arbitrate between drivers
    throw UnsupportedExceptionVS("net drive strength", sm, net.location);
  }

  // a port's internal net belongs to the instantiating scope: port resolution
  // resolves references to it one level up, so declaring it here would
  // introduce an unreferenced name that shadows the parent's net
  if (portResolutionVS(net)) {
    if (net.getInitializer() || portDeclarationInitializerVS(net)) {
      // The net is not declared here, so its declaration assignment (an
      // implicit continuous assign, LRM 10.5) would have to be emitted onto the
      // parent's connection expression, which the trailer cannot name. Dropping
      // it leaves the parent's net with one driver fewer, and none at all in
      // the common `output out; wire out = e;` shape.
      throw UnsupportedExceptionVS(
          "declaration assignment on a connected port's net", sm, net.location);
    }
    visitDefault(net);
    return;
  }
  declareValue(net);

  // LRM 6.6: an undriven net reads z, where an undriven variable reads x. The
  // `( declared )` trailer carries a name and a width and nothing else, so
  // "net" is not a fact the encoder is given: it has to be shipped as sigma_0,
  // which is what `( init )` pins. A driver overwrites its own range at
  // its first firing, exactly as a simulator's does. Pinned for every net, not
  // only the ones a driver leaves partly undriven.
  auto entries = valueEntries(net);
  for (auto &entry : entries) {
    initial_values.push_back(
        (initial_t){entry, std::to_string(entry.width) + "'b" +
                               std::string((size_t)entry.width, 'z')});
  }

  // A net declaration assignment is an implicit continuous assign (LRM 10.5),
  // not a sigma_0, so it bypasses recordInitializer and emits the same block a
  // written-out `assign` would. getInitializer() gives the bare RHS, and the
  // syntax only allows the whole net as the lhs, so no visitor is needed.
  if (const Expression *init = net.getInitializer()) {
    if (entries.size() != 1) {
      // a scalarized unpacked-array net: one lhs name cannot name all the
      // elements the trailer declared
      throw UnsupportedExceptionVS(
          "declaration assignment on an unpacked array net", sm, net.location);
    }
    std::string lhs = scopedNameVS(scope, net.name);
    // the driver must be recorded, or `wire w = a; assign w = b;` stops being
    // resolved (and, for a net kind that has no resolution, stops being
    // rejected)
    mergeDrivers({(driver_t){lhs, true, 0, 0, net.location}}, blocks.size());
    emitContinuousAssign(lhs + ' ', *init);
  }

  visitDefault(net);
}

void VerySmol::handle(const VariableSymbol &var) {
  if (portResolutionVS(var)) {
    if (var.getInitializer() || portDeclarationInitializerVS(var)) {
      // The variable is not declared here, so its sigma_0 would have to be
      // pinned on the parent's connection expression, which `( init ... )`
      // cannot name. Dropping it would leave the parent's net x at time zero
      // instead of the written value.
      throw UnsupportedExceptionVS(
          "declaration initializer on a connected port", sm, var.location);
    }
    return;
  }
  // declareValue first: typeWidthVS rejects types the trailer can't represent
  declareValue(var);
  recordInitializer(var);
}
