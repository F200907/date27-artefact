// VerySmol: what drives a name. Procedural blocks, subroutine frames and
// continuous assigns, then the multi-driver resolution that runs at finish().
#include "verysmol.hpp"
#include "../logger.hpp"
#include "exceptions.hpp"
#include "expression_visitor.hpp"
#include "refusal_names.hpp"
#include "slang/ast/Compilation.h"
#include "slang/ast/Expression.h"
#include "slang/ast/Symbol.h"
#include "slang/ast/TimingControl.h"
#include "slang/ast/statements/MiscStatements.h"
#include "slang/ast/symbols/SubroutineSymbols.h"
#include "slang/syntax/SyntaxNode.h"
#include "slang/text/SourceManager.h"
#include "statement_visitor.hpp"
#include "types.hpp"
#include "verysmol_internal.hpp"
#include <algorithm>
#include <ostream>
#include <sstream>
#include <string>
#include <vector>

// `--star-is-comb`: the controlled statement of an `always @* S;`, or nullptr
// when this block is not that shape. `always begin @* ... end` is excluded: the
// event control has to be the body for dropping it to leave `always_comb`'s
// run-then-wait shape behind.
static const Statement *implicitEventBody(const ProceduralBlockSymbol &block) {
  if (block.procedureKind != ProceduralBlockKind::Always) {
    return nullptr;
  }
  const Statement &body = block.getBody();
  if (body.kind != StatementKind::Timed) {
    return nullptr;
  }
  auto &timed = body.as<TimedStatement>();
  if (timed.timing.kind != slang::ast::TimingControlKind::ImplicitEvent) {
    return nullptr;
  }
  return &timed.stmt;
}

void VerySmol::handle(const ProceduralBlockSymbol &block) {
  std::ostringstream tmp;
  StatementVisitor stmtVisitor(sm, compilation, tmp, scope, loops);
  if (auto *syntax = block.getSyntax()) {
    stmtVisitor.encloseIn(syntax->sourceRange());
  }

  const Statement &stmt = block.getBody();
  // Under `--star-is-comb`, `always @* S;` translates as `S` alone and is
  // emitted as `( always_comb S )`, the encoder synthesising the trailing
  // level-wait. Refused for an `S` carrying a timing control, which LRM
  // 9.2.2.2.2 forbids in an `always_comb`. The trial visit is thrown away
  // rather than reused because a visitor accumulates drivers and positions.
  bool comb_star = false;
  if (star_is_comb) {
    if (const Statement *controlled = implicitEventBody(block)) {
      std::ostringstream trial;
      StatementVisitor probe(sm, compilation, trial, scope, loops);
      probe.visit(*controlled);
      comb_star = !probe.hasTiming(StatementVisitor::Timing::Event) &&
                  !probe.hasTiming(StatementVisitor::Timing::Delay);
      if (comb_star) {
        stmtVisitor.visit(*controlled);
      }
    }
  }
  if (!comb_star) {
    stmtVisitor.visit(stmt);
  }
  // NO_BLOCK: a procedural write to a net is an elaboration error slang has
  // already reported, so nothing renameable can reach here.
  mergeDrivers(stmtVisitor.getDrivers());
  uint32_t thisLabel = label;
  std::ostringstream text;
  text << "( block " << label++ << ' ';

  if (comb_star) {
    text << "( always_comb " << tmp.str();
    text << ") )\n";
    emitBlock(text.str());
    // +1 for the synthesised trailing Wait, exactly as a written
    // `always_comb` is counted below.
    atomic_sets.push_back((atomic_t){thisLabel, stmtVisitor.getPositions() + 1});
    return;
  }

  switch (block.procedureKind) {
  case ProceduralBlockKind::Initial: {
    if (stmtVisitor.hasTiming(StatementVisitor::Timing::Event)) {
      LOG(Warn) << "event control not allowed in initial block" << std::endl;
      throw UnsupportedExceptionVS("event control in an initial block", sm,
                                   block.location);
    }
    text << "( initial " << ' ' << tmp.str();
    break;
  }
  case slang::ast::ProceduralBlockKind::Always: {
    text << "( always ";
    text << tmp.str();

    break;
  }
  case slang::ast::ProceduralBlockKind::AlwaysComb: {
    text << "( always_comb " << tmp.str();
    break;
  }
  case slang::ast::ProceduralBlockKind::AlwaysFF: {
    text << "( always_ff " << tmp.str();
    break;
  }
  case slang::ast::ProceduralBlockKind::AlwaysLatch:
    throw UnsupportedExceptionVS("always_latch block", sm, block.location);
  case slang::ast::ProceduralBlockKind::Final:
    throw UnsupportedExceptionVS("final block", sm, block.location);
  }
  // once for initial/always_comb/always_ff, once for block
  text << ") )\n";
  emitBlock(text.str());

  // recorded for every block kind; `--simulator-order` only gates emission.
  // always_comb counts the synthesised trailing Wait, matching Model::flatten.
  bool comb = block.procedureKind == slang::ast::ProceduralBlockKind::AlwaysComb;
  atomic_sets.push_back(
      (atomic_t){thisLabel, stmtVisitor.getPositions() + (comb ? 1 : 0)});
}

void VerySmol::handle(const SubroutineSymbol &subroutine) {
  // functions and tasks alike are inlined at their call sites
  // (StatementVisitor::expandCall); formals, locals and (for a function) the
  // return variable become module-level state named <subroutine>.<var>, so
  // statics persist between calls. No visitDefault: the body must not be
  // emitted as a block.
  checkIdSegmentVS(subroutine.name, sm, subroutine.location);
  // The same claim instances and values make. It is also what makes an instance
  // `f` beside a function `f` a diagnosed collision rather than a silent weld,
  // since both reach for `<scope>.f`.
  claimName(scopePrefixVS(scope) + std::string(subroutine.name), subroutine,
            subroutine.location);
  std::vector<const VariableSymbol *> vars;
  StatementVisitor::functionVariables(subroutine, vars);
  for (auto *v : vars) {
    checkIdSegmentVS(v->name, sm, v->location);
    // An unpacked array local scalarizes into one frame name per element,
    // `<scope>.<fn>.<var>.<i>`, with the names and the refusals a module-level
    // memory gets, since valueEntries does both.
    //
    // A formal is the exception: LRM 13.5.1 copy-in and copy-out are one
    // assignment per argument, and there is no per-element form for them at the
    // call site.
    if (v->kind == SymbolKind::FormalArgument) {
      std::vector<slang::ConstantRange> dims;
      unpackedDimsVS(v->getType(), dims);
      if (!dims.empty()) {
        throw UnsupportedExceptionVS(
            "unpacked array/memory as a subroutine argument", sm, v->location);
      }
    }
    // through declareEntries, not straight into the trailer: skipping the claim
    // would let `top.f.x` name an instance's variable and this frame's at once
    declareEntries(valueEntries(*v, functionVarSuffixVS(subroutine.name,
                                                        v->name)),
                   *v, v->location);
  }
}

void VerySmol::handle(const ContinuousAssignSymbol &contAssign) {
  if (contAssign.getDelay()) {
    LOG(Warn) << "delay in continuous assignment" << std::endl;
    // spelled to sit beside `net delay`, `gate delay` and
    // `continuous-assign drive strength`: one cause, one census row
    throw UnsupportedExceptionVS("continuous-assign delay", sm,
                                 contAssign.location);
  }
  {
    auto [strength0, strength1] = contAssign.getDriveStrength();
    if (strength0 || strength1) {
    // strengths arbitrate between drivers, which are resolved here, so they
    // are refused as a net's own strength is (handle(NetSymbol))
      throw UnsupportedExceptionVS("continuous-assign drive strength", sm,
                                   contAssign.location);
    }
  }

  auto assignment = contAssign.getAssignment().as_if<AssignmentExpression>();
  if (!assignment) {
    throw UnsupportedExceptionVS(
        "continuous assign that is not an assignment (" +
            expressionNameVS(contAssign.getAssignment()) + ")",
        sm, contAssign.location);
  }
  if (!assignment->isBlocking()) {
    LOG(Warn) << "non-blocking assignment in continuous assign" << std::endl;
    throw UnsupportedExceptionVS(
        "non-blocking assignment in a continuous assign", sm,
        contAssign.location);
  }
  switch (assignment->left().kind) {
  case ExpressionKind::NamedValue:
  case ExpressionKind::RangeSelect:
  case ExpressionKind::ElementSelect:
  case ExpressionKind::Concatenation:
    break;
  default:
    throw UnsupportedExceptionVS(expressionNameVS(assignment->left()) +
                                     " as a continuous-assign target",
                                 sm, assignment->left().sourceRange.start());
  }
  loopvars_t emptyLoopVars;
  std::ostringstream lhs;
  ExpressionVisitor visitorLHS(sm, compilation, lhs, scope,
                               emptyLoopVars);
  if (visitorLHS.isDynamicUnpackedWrite(assignment->left())) {
    // would need the guarded per-element expansion, which has no
    // single-expression form for the assign target
    throw UnsupportedExceptionVS("dynamic unpacked-array index in continuous "
                                 "assign",
                                 sm, contAssign.location);
  }
  visitorLHS.recordDriver(assignment->left());
  mergeDrivers(visitorLHS.drivers, blocks.size());
  // the LHS (its own index/part-select offsets, if any) is its own
  // self-determined subtree
  visitorLHS.markInertCasts(assignment->left());
  // the target of a continuous assign, likewise
  visitorLHS.lvalueContext = true;
  visitorLHS.visit(assignment->left());

  emitContinuousAssign(lhs.str(), assignment->right());
}

void VerySmol::emitContinuousAssign(std::string lhs, const Expression &rhs) {
  loopvars_t emptyLoopVars;
  if (StatementVisitor::hasUserCalls(rhs)) {
    // the assign form has no place for the hoisted call expansions, so an
    // assign whose RHS calls a function becomes a combinational block
    std::ostringstream body;
    StatementVisitor stmtVisitor(sm, compilation, body, scope, loops);
    body << "( ls ";
    stmtVisitor.inlineCallsOf(rhs);
    body << "( := ";
    std::string head =
        "( block " + std::to_string(label) + " ( always_comb " + body.str();
    body.str("");
    ExpressionVisitor visitorRHS(sm, compilation, body, scope,
                                 emptyLoopVars);
    // an `assign` RHS is a self-determined subtree
    visitorRHS.markInertCasts(rhs);
    visitorRHS.visit(rhs);
    uint32_t thisLabel = label++;
    emitAssignBlock(std::move(head), std::move(lhs), body.str() + ") ) ) )\n");
    // a continuous assign is a single indivisible action, and here it becomes
    // an always_comb process with a multi-statement body, so it must stay
    // atomic. Count: hoisted call expansions, the `( := lhs ... )` written
    // directly, plus the synthesised always_comb trailing wait.
    atomic_sets.push_back(
        (atomic_t){thisLabel, stmtVisitor.getPositions() + 1 + 1});
    return;
  }

  std::ostringstream rhsText;
  ExpressionVisitor visitorRHS(sm, compilation, rhsText, scope,
                               emptyLoopVars);
  visitorRHS.markInertCasts(rhs);
  visitorRHS.visit(rhs);

  emitAssignBlock("( block " + std::to_string(label++) + " ( assign ",
                  std::move(lhs), rhsText.str() + ") ) ");
}

// The IR spelling of a driver ghost: a `.`-suffixed segment of the net it
// resolves into, led by the translator's reserved `_`. checkIdSegmentVS
// requires every source segment to start with a letter, so no SystemVerilog
// name can produce a `_`-leading segment (docs/naming-contract.md, "Reserved
// segments"). resolveMultiDrivers checks for the collision anyway.
static std::string driverGhostVS(const std::string &net, size_t index) {
  return net + "._d" + std::to_string(index);
}

// Rewrite a rendered assignment target to name a driver ghost. The net's flat
// name appears in it as a whole whitespace-delimited token, and as the last
// such token: `( select <msb> <lsb> <value> )` puts the value last, so the base
// name stays innermost-last however the selects nest.
static void renameTargetVS(std::string &target, const std::string &from,
                           const std::string &to, slang::SourceManager &sm,
                           slang::SourceLocation location) {
  size_t found = std::string::npos;
  for (size_t i = 0; i < target.size();) {
    size_t end = target.find(' ', i);
    if (end == std::string::npos) {
      end = target.size();
    }
    if (target.compare(i, end - i, from) == 0) {
      found = i;
    }
    i = end + 1;
  }
  if (found == std::string::npos) {
    // Unreachable: the caller only renames a target the driver analysis read
    // this very name out of. A throw and not an assert, since leaving the
    // target unrenamed would emit two blocks driving one net.
    throw UnsupportedExceptionVS(
        "driver target '" + target + "' does not name '" + from + "'", sm,
        location);
  }
  target.replace(found, from.size(), to);
}

// `( select <hi> <lo> <name> ) `, or the bare name for a whole-target driver.
// A select bound is a position, spelled the way ExpressionVisitor::emitPosition
// spells one, so a resolution block and the driver blocks it reads cannot
// describe one range two ways.
static std::string driverTermVS(const std::string &name, const driver_t &d,
                                slang::SourceManager &sm) {
  if (d.wholeTarget) {
    return name + ' ';
  }
  auto position = [&](int32_t p) {
    return constantLiteralVS(
        slang::ConstantValue(slang::SVInt(32, (uint64_t)p, /*isSigned=*/true)),
        sm, d.location);
  };
  return "( select " + position(d.hi) + ' ' + position(d.lo) + ' ' + name +
         " ) ";
}

// The IR spelling of a net kind's resolution table, as the `( resolve <kind>
// … )` head names it: `wire` is LRM 6.6.1's Table 6-2, `wand`/`wor` are
// 6.6.3's Table 6-3/6-4. The tables themselves are the encoder's, because all
// three distinguish x from z and only it knows whether the model does.
// Everything else, `tri` included, is nullptr.
static const char *resolutionOfVS(NetType::NetKind kind) {
  switch (kind) {
  case NetType::Wire:
    return "wire";
  case NetType::WAnd:
    return "wand";
  case NetType::WOr:
    return "wor";
  default:
    return nullptr;
  }
}

void VerySmol::resolveMultiDrivers() {
  for (auto &name : driverOrder) {
    auto &ds = drivers[name];
    if (ds.size() < 2) {
      continue;
    }
    // a conflict group is the set of drivers writing the same range: two
    // drivers of `w[1:0]` and two of `w[3:2]` are two independent resolutions,
    // and one driver of a range is no resolution at all
    std::vector<std::vector<const net_driver_t *>> groups;
    for (auto &nd : ds) {
      auto same = std::find_if(
          groups.begin(), groups.end(), [&](const auto &g) {
            const driver_t &a = g.front()->driver, &b = nd.driver;
            return a.wholeTarget == b.wholeTarget &&
                   (a.wholeTarget || (a.lo == b.lo && a.hi == b.hi));
          });
      if (same == groups.end()) {
        groups.push_back({&nd});
      } else {
        same->push_back(&nd);
      }
    }
    // groups that overlap without coinciding would need a per-bit resolution;
    // widening to the union would invent a second driver for bits that have one
    for (size_t i = 0; i < groups.size(); ++i) {
      for (size_t j = i + 1; j < groups.size(); ++j) {
        if (driversConflictVS(groups[i].front()->driver,
                             groups[j].front()->driver)) {
          throw UnsupportedExceptionVS(
              "'" + name + "' has overlapping but unequal driver ranges", sm,
              groups[j].front()->driver.location);
        }
      }
    }

    size_t ghost = 0;
    for (auto &group : groups) {
      if (group.size() < 2) {
        continue;
      }
      auto unresolvable = [&]() {
        // the one message every multi-driver refusal prints
        return UnsupportedExceptionVS(
            "'" + name + "' is driven by more than one block", sm,
            group[1]->driver.location);
      };
      // The net's own declaration carries the kind and the width. A driver of a
      // name nothing declared is a net resolved away through its port, a port's
      // internal net, whose real drivers live in another scope.
      auto found = flatNames.find(name);
      const NetSymbol *net =
          found == flatNames.end() ? nullptr
                                   : found->second->as_if<NetSymbol>();
      if (!net) {
        throw unresolvable();
      }
      const char *how = resolutionOfVS(net->netType.netKind);
      if (!how) {
        throw unresolvable();
      }
      // A driver whose target this translator did not render as a single name
      // cannot be renamed: an output port connection or a
      // concatenation target. Dropping it from the resolution silently is the
      // class of wrong answer this tool refuses.
      for (auto *nd : group) {
        if (nd->block == NO_BLOCK) {
          throw unresolvable();
        }
      }

      int width = typeWidthVS(net->getType(), sm, net->location);
      const driver_t &range = group.front()->driver;

      std::vector<std::string> terms;
      for (auto *nd : group) {
        std::string ghostName = driverGhostVS(name, ghost++);
        if (flatNames.count(ghostName)) {
          throw UnsupportedExceptionVS(
              "driver ghost '" + ghostName + "' collides with a declared name",
              sm, net->location);
        }
        // the ghost holds one driver's whole contribution and is as wide as
        // the net, so a ranged driver keeps its select on both sides
        declared_variables.push_back((variable_t){ghostName, {}, width});
        renameTargetVS(blocks[nd->block].lhs, name, ghostName, sm,
                       nd->driver.location);
        terms.push_back(driverTermVS(ghostName, range, sm));
      }

      std::string rhs = "( resolve " + std::string(how) + ' ';
      for (auto &term : terms) {
        rhs += term;
      }
      rhs += ") ";
      emitBlock("( block " + std::to_string(label++) + " ( assign " +
                driverTermVS(name, range, sm) + rhs + ") ) ");
    }
  }
}

void VerySmol::finish() {
  resolveMultiDrivers();
  for (auto &b : blocks) {
    out << b.head << b.lhs << b.tail;
  }
}
