#pragma once
#include "exceptions.hpp"
#include "slang/ast/Expression.h"
#include "slang/ast/Symbol.h"
#include "slang/ast/symbols/BlockSymbols.h"
#include "slang/ast/symbols/InstanceSymbols.h"
#include "slang/ast/symbols/ValueSymbol.h"
#include "slang/numeric/SVInt.h"
#include "slang/text/SourceLocation.h"
#include <cctype>
#include <cstdint>
#include <string>
#include <utility>
#include <string_view>
#include <unordered_map>

// A leaf name segment reaching the IR must match the grammar's `id` rule
// (mirrored by vs_lint.py's ID_RE): escaped identifiers and internal
// disambiguated names like `Mcount_cnt_xor<3>11` fail this. Mangling would be
// silently lossy, so this throws rather than repairs; every naming-contract
// join validates raw inputs through here first.
inline void checkIdSegmentVS(std::string_view name, slang::SourceManager &sm,
                             slang::SourceLocation location) {
  bool ok = !name.empty() &&
            (std::isalpha(static_cast<unsigned char>(name.front())) != 0);
  for (size_t i = 0; ok && i < name.size(); ++i) {
    unsigned char c = static_cast<unsigned char>(name[i]);
    ok = std::isalnum(c) != 0 || c == '_';
  }
  if (!ok) {
    throw UnsupportedExceptionVS(
        "name '" + std::string(name) + "' cannot be represented in the IR",
        sm, location);
  }
}
typedef std::unordered_map<const slang::ast::ValueSymbol *, slang::SVInt>
    loopvars_t;

// The enclosing scopes a flat name is built from, outermost first. Each element
// is a symbol scopeSegmentNameVS can name: an InstanceSymbol or a
// GenerateBlockSymbol. A SubroutineSymbol never enters the
// live vector, but enclosingScopeVS produces one, since a hierarchical
// reference into a frame has to spell it.
typedef std::vector<const slang::ast::Symbol *> scope_t;

// Entering an instance or a generate block: append it to the scope. Visiting
// the body can throw, so the matching pop belongs in a
// destructor rather than after the call.
class ScopePushVS {
public:
  ScopePushVS(scope_t &scope, const slang::ast::Symbol &sym) : scope(scope) {
    scope.push_back(&sym);
  }
  ~ScopePushVS() { scope.pop_back(); }
  ScopePushVS(const ScopePushVS &) = delete;
  ScopePushVS &operator=(const ScopePushVS &) = delete;

private:
  scope_t &scope;
};

// The flat-name scheme is stated in terms of the live scope, so running an
// inlined subroutine body in the instance that declares it means replacing it
// for the duration: `other_inst.t()` reads that instance's variables through
// its port connections, not the caller's. Restored by the destructor.
// ConnectionScopeVS (expression_visitor.hpp) is the same move for a port.
class ScopeSwapVS {
public:
  ScopeSwapVS(scope_t &scope, scope_t newScope)
      : scope(scope), savedScope(std::move(newScope)) {
    std::swap(this->scope, savedScope);
  }
  ~ScopeSwapVS() { std::swap(scope, savedScope); }
  ScopeSwapVS(const ScopeSwapVS &) = delete;
  ScopeSwapVS &operator=(const ScopeSwapVS &) = delete;

private:
  scope_t &scope;
  scope_t savedScope;
};

typedef struct var {
  std::string name;
  scope_t scope;
  int width;
} variable_t;

// One `( init <var> <value> )` form: sigma_0(v) = e for a declaration
// initializer. Reuses variable_t so the flat
// name joins like the declared/inputs trailers, but carries a bare name (no
// [width] suffix), one entry per scalarized array element.
typedef struct initial {
  variable_t var;
  std::string literal;
} initial_t;

// One `( atomic <label> 1 ... n )` trailer: the flattened position count `n` of
// block `label`'s body, as bmc_nuxmv's Flattener::place counts it. Populated
// for every block unconditionally; `--simulator-order` only gates emission.
typedef struct atomic {
  uint32_t label;
  size_t positions;
} atomic_t;

// One write to a net, recorded per block so several drivers on one net can be
// resolved once the count is final: `wire`/`wand`/`wor` become driver ghosts
// plus a resolution block, any other net kind is refused because the IR cannot
// express strength resolution. Only nets are tracked: several processes writing
// one variable is ordinary Verilog.
typedef struct driver {
  std::string name;
  // true when the written range is not statically known (whole-name write, or
  // a select with a non-constant index); conflicts with every other driver
  // of the same name
  bool wholeTarget;
  int32_t lo, hi; // inclusive bit range, valid when !wholeTarget
  slang::SourceLocation location;
} driver_t;

// Whether two drivers clash. The caller (VerySmol::mergeDrivers) buckets by
// name, so this compares ranges only: same-name drivers clash unless both
// write statically known, disjoint bits (`assign w[1:0]=a; assign w[3:2]=b;`).
inline bool driversConflictVS(const driver_t &a, const driver_t &b) {
  if (a.wholeTarget || b.wholeTarget) {
    return true;
  }
  return a.lo <= b.hi && b.lo <= a.hi;
}

// One element of a scalarized unpacked array or instance array:
// <base>.<source-index>. Declaration and reference sites must agree, so both
// go through here.
inline std::string arrayElemNameVS(std::string_view base, int32_t index) {
  return std::string(base) + '.' + std::to_string(index);
}

// The mangled name an instance contributes to the flat scope prefix: a plain
// instance is its own name; an element of an instance array is unnamed in
// slang, so it becomes <array>.<source-index> (elements[p] holds source
// index range.lower() + p, matching the unpacked-array scheme).
inline std::string instanceNameVS(const slang::ast::InstanceSymbol &inst) {
  if (inst.arrayPath.empty()) {
    return std::string(inst.name);
  }
  auto &array = inst.getParentScope()
                    ->asSymbol()
                    .as<slang::ast::InstanceArraySymbol>();
  int32_t index = array.range.lower() + (int32_t)inst.arrayPath.back();
  return arrayElemNameVS(array.getArrayName(), index);
}

// The name segment a generate block contributes. SystemVerilog already names
// these scopes (27.4), so the segment is taken and not invented; the only
// departure is the index, spelled `<name>.<idx>` rather than the LRM's
// `<name>[<i>]`, whose brackets the IR's `id` rule has no room for. Same
// scheme as instance arrays and scalarized memories.
//
// Only ever asked about an instantiated block whose index
// VerySmol::handle(GenerateBlockSymbol) has already accepted; the fallback
// below keeps this total.
inline std::string
generateBlockNameVS(const slang::ast::GenerateBlockSymbol &block) {
  const slang::SVInt *index = block.getArrayIndex();
  if (!index) {
    return block.getExternalName();
  }
  auto &array = block.getParentScope()
                    ->asSymbol()
                    .as<slang::ast::GenerateBlockArraySymbol>();
  return arrayElemNameVS(array.getExternalName(),
                         index->as<int32_t>().value_or(0));
}

// The segment one enclosing scope contributes to a flat name: an instance, a
// generate block, or a subroutine frame (reached only through
// enclosingScopeVS).
inline std::string scopeSegmentNameVS(const slang::ast::Symbol &sym) {
  switch (sym.kind) {
  case slang::ast::SymbolKind::Instance:
    return instanceNameVS(sym.as<slang::ast::InstanceSymbol>());
  case slang::ast::SymbolKind::GenerateBlock:
    return generateBlockNameVS(sym.as<slang::ast::GenerateBlockSymbol>());
  default:
    return std::string(sym.name);
  }
}

// The flat-name prefix of everything declared in `scope`:
// one scopeSegmentNameVS segment per enclosing scope, each followed by a dot.
// Every emitter of a name must go through this.
inline std::string scopePrefixVS(const scope_t &scope) {
  std::string prefix;
  for (auto *sym : scope) {
    prefix += scopeSegmentNameVS(*sym);
    prefix += '.';
  }
  return prefix;
}

// A plain variable's flat name.
inline std::string scopedNameVS(const scope_t &scope, std::string_view var) {
  std::string name = scopePrefixVS(scope);
  name += var;
  return name;
}

// The <function>.<var> frame segment, without a scope prefix;
// the return variable is the case var == function. Every reference prefixes it
// through subroutineVarNameVS (expression_visitor.hpp), which walks the
// subroutine's own parent chain: the live scope vector is the calling one.
inline std::string functionVarSuffixVS(std::string_view function,
                                       std::string_view var) {
  std::string name(function);
  name += '.';
  name += var;
  return name;
}
