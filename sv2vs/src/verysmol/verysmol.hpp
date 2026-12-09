#pragma once

#include "slang/ast/ASTVisitor.h"
#include "slang/ast/Compilation.h"
#include "slang/ast/symbols/BlockSymbols.h"
#include "slang/ast/symbols/CompilationUnitSymbols.h"
#include "slang/ast/symbols/InstanceSymbols.h"
#include "slang/ast/symbols/MemberSymbols.h"
#include "slang/ast/symbols/SubroutineSymbols.h"
#include "slang/ast/symbols/VariableSymbols.h"
#include "slang/text/SourceManager.h"
#include "types.hpp"
#include <cstdint>

using namespace slang::ast;

class VerySmol : public ASTVisitor<VerySmol, VisitFlags::AllGood> {
protected:
  slang::SourceManager &sm;
  Compilation &compilation;
  std::ostream &out;
  scope_t scope;
  uint32_t label = 0;

  // One emitted block, held back until the walk ends: a net's driver count is
  // only known once every block has been seen, and a driver ghost is a rename
  // of the target already rendered here.
  struct pending_block_t {
    std::string head; // text before the assignment target
    std::string lhs;  // the rendered target, empty for a block that has none
    std::string tail; // text after it
  };
  std::vector<pending_block_t> blocks;
  // `block` index of a driver whose target this translator renders itself, and
  // can therefore rename into a driver ghost.
  static constexpr size_t NO_BLOCK = (size_t)-1;
  // One recorded driver of a net, with the block whose lhs names it.
  struct net_driver_t {
    driver_t driver;
    size_t block; // NO_BLOCK when the driver has no renameable target
  };

  void emitBlock(std::string text);
  void emitAssignBlock(std::string head, std::string lhs, std::string tail);

  // drivers seen so far, bucketed by flat name. Conflicts are not rejected
  // here: several drivers of a resolvable net kind become driver ghosts and a
  // resolution block, which is only decidable once the count is final.
  std::unordered_map<std::string, std::vector<net_driver_t>> drivers;
  // net names in first-seen order, so resolution assigns ghost names, labels
  // and trailer entries deterministically (the map above does not)
  std::vector<std::string> driverOrder;
  // flat name -> the symbol that claimed it, for every declaration kind at
  // once. LRM 1800-2023 3.13(e) unifies instance names, functions, tasks, named
  // blocks, nets and variables into one module name space, and slang does not
  // enforce it (it accepts an instance `f` beside a function `f`), so this map
  // is that rule's enforcement rather than a guard of our own. One map, not one
  // per kind: per-kind maps never compare across kinds, and a collision would
  // be invisible in structurally valid IR. Every claim goes through claimName.
  std::unordered_map<std::string, const slang::ast::Symbol *> flatNames;
  // claims `flat` for `sym`, or throws if a different symbol already holds
  // it. The same symbol re-claiming is legitimate: a scalarized unpacked array
  // yields several entries sharing one ValueSymbol.
  void claimName(const std::string &flat, const slang::ast::Symbol &sym,
                 slang::SourceLocation location);
  // records one block's drivers. `block` is that block's index in `blocks`
  // when its target is a single name this translator renders (so resolution
  // may rename it), NO_BLOCK otherwise: a port connection, a concatenation
  // target, a procedural write.
  void mergeDrivers(const std::vector<driver_t> &blockDrivers,
                    size_t block = NO_BLOCK);
  // turns every multi-driven net into per-driver ghosts plus a resolution
  // block, or throws for the nets whose kind or shape has no such form
  void resolveMultiDrivers();
  // scalarized trailer entries for a value symbol: one per element for an
  // unpacked array, otherwise a single entry. `base` names them: the
  // symbol's own name, or a subroutine frame's `<fn>.<var>` suffix
  std::vector<variable_t> valueEntries(const ValueSymbol &sym,
                                       std::string_view base);
  std::vector<variable_t> valueEntries(const ValueSymbol &sym) {
    return valueEntries(sym, sym.name);
  }
  void declareValue(const ValueSymbol &sym);
  // claims every entry's flat name for `sym`, then appends them to the trailer.
  // Shared by a module-level declaration and a subroutine frame's variables, so
  // the two cannot disagree about which names are checked.
  void declareEntries(std::vector<variable_t> entries,
                      const slang::ast::Symbol &sym,
                      slang::SourceLocation location);
  // pins a constant-foldable declaration initializer into initial_values, else
  // throws. Not a ValueSymbol overload: a net's declaration assignment is an
  // implicit continuous assign (LRM 10.5), not a sigma_0, so nets must not
  // reach here.
  void recordInitializer(const VariableSymbol &var);
  // emits a continuous-assign block driving rendered `lhs` from `rhs`,
  // promoting to always_comb when `rhs` calls a function; also the implicit
  // continuous assign of a net declaration assignment. `lhs` is kept as its own
  // piece of the pending block so resolution can rename it.
  void emitContinuousAssign(std::string lhs, const Expression &rhs);
  // moves the top module's `input` (and undriven `inout`) ports from
  // declared_variables to input_variables; only the top instance qualifies.
  void classifyTopInputs(const InstanceSymbol &top);

public:
  VerySmol(slang::SourceManager &sm, Compilation &compilation,
           std::ostream &out);

  // `--star-is-comb`: lower `always @* S;` as `( always_comb S )` instead of
  // `( always ( event ( ... ) S ) )`. Off by default, LRM 9.2.2.2.2 making the
  // event control the standard's reading. Set before visit(); see
  // handle(ProceduralBlockSymbol).
  bool star_is_comb = false;

  // `--loops`: translate a loop as the IR's own `( while ... )` /
  // `( dowhile ... )` / `( forever ... )` instead of unrolling it. Off by
  // default, so the emitted IR stays byte-identical without the flag. Set
  // before visit().
  bool loops = false;

  std::vector<variable_t> declared_variables;
  std::vector<variable_t> input_variables;
  std::vector<initial_t> initial_values;
  // one entry per procedural block and per function-call-promoted always_comb
  // continuous assign; `--simulator-order` only gates emission, not population.
  std::vector<atomic_t> atomic_sets;

  void handle(const InstanceSymbol &instance);
  void handle(const InstanceArraySymbol &instanceArray);
  void handle(const PrimitiveInstanceSymbol &primitive);
  void handle(const GenerateBlockSymbol &block);
  void handle(const NetSymbol &net);
  void handle(const VariableSymbol &var);
  void handle(const ProceduralBlockSymbol &block);
  void handle(const SubroutineSymbol &subroutine);
  void handle(const ContinuousAssignSymbol &assign);

  // Resolves multiply-driven nets and writes every block out, in visit order.
  // Must be called once, after the traversal and before the trailers are
  // emitted: it is what appends the driver ghosts to declared_variables.
  void finish();
};
