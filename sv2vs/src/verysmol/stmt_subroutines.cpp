// StatementVisitor: subroutine inlining. Finds the user calls in an
// expression, checks each call site is inlinable, and expands it with its
// copy-in/copy-out argument moves.
#include "statement_visitor.hpp"
#include "exceptions.hpp"
#include "expression_visitor.hpp"
#include "slang/ast/ASTVisitor.h"
#include "slang/ast/symbols/BlockSymbols.h"
#include "slang/ast/symbols/VariableSymbols.h"
#include "slang/ast/types/Type.h"
#include "slang/syntax/AllSyntax.h"
#include "slang/text/SourceManager.h"
#include "statement_visitor_internal.hpp"
#include "types.hpp"
#include <algorithm>
#include <variant>

StatementVisitor::StatementVisitor(slang::SourceManager &sm,
                                   Compilation &compilation, std::ostream &out,
                                   scope_t &scope, bool nativeLoops)
    : sm(sm), out(out), scope(scope),
      compilation(compilation), nativeLoops(nativeLoops),
      visitor(sm, compilation, out, scope, loopVariables) {}

namespace {
// collects user (non-system) calls in post-order: nested calls appear before
// the calls whose arguments contain them
struct CallCollector : public ASTVisitor<CallCollector, VisitFlags::Expressions> {
  std::vector<const CallExpression *> calls;
  void handle(const CallExpression &call) {
    visitDefault(call);
    if (!call.isSystemCall()) {
      calls.push_back(&call);
    }
  }
};

std::vector<const CallExpression *> collectUserCalls(const Expression &expr) {
  CallCollector collector;
  expr.visit(collector);
  return std::move(collector.calls);
}

// LRM 13.5.1: an output or inout formal is copied back to its actual at
// return. slang binds such an argument as an AssignmentExpression whose
// left() is the actual lvalue and whose right() is a placeholder carrying
// only the formal's type, so the actual is reached through the left.
const Expression &actualLValue(const Expression &arg) {
  return arg.as<AssignmentExpression>().left();
}

bool copiesOut(ArgumentDirection direction) {
  return direction == ArgumentDirection::Out ||
         direction == ArgumentDirection::InOut;
}

// The instance body a subroutine is declared in; nullptr for one declared
// outside every instance (a package, the compilation unit).
const InstanceBodySymbol *declaringInstanceBody(const SubroutineSymbol &sub) {
  const Scope *s = sub.getParentScope();
  while (s) {
    auto &sym = s->asSymbol();
    if (sym.kind == SymbolKind::InstanceBody) {
      return &sym.as<InstanceBodySymbol>();
    }
    if (sym.kind == SymbolKind::Root ||
        sym.kind == SymbolKind::CompilationUnit) {
      return nullptr;
    }
    s = sym.getParentScope();
  }
  return nullptr;
}

// Whether a subroutine body can block. Only a task can: a function body may
// not carry a timing control (LRM 13.4.4).
struct TimingControlFinder
    : public ASTVisitor<TimingControlFinder, VisitFlags::Statements> {
  bool found = false;
  void handle(const TimedStatement &timed) {
    found = true;
    visitDefault(timed);
  }
};

bool bodyCanBlock(const SubroutineSymbol &sub) {
  TimingControlFinder finder;
  sub.getBody().visit(finder);
  return finder.found;
}
} // namespace

bool hasCopyOutArguments(const SubroutineSymbol &sub) {
  auto formals = sub.getArguments();
  return std::any_of(formals.begin(), formals.end(),
                     [](const FormalArgumentSymbol *formal) {
                       return copiesOut(formal->direction);
                     });
}

bool StatementVisitor::hasUserCalls(const Expression &expr) {
  return !collectUserCalls(expr).empty();
}

void StatementVisitor::functionVariables(
    const Scope &scope, std::vector<const VariableSymbol *> &vars) {
  for (auto &member : scope.members()) {
    if (member.kind == SymbolKind::Variable ||
        member.kind == SymbolKind::FormalArgument) {
      // A non-ANSI port and its separate data declaration (`input [7:0] x;
      // reg [7:0] x;`, LRM 13.3) are one object: slang merges them into the
      // formal but leaves the variable in the member list, where it would
      // declare the same flat name twice. The name map holds the survivor.
      // Same-named locals in sibling blocks each survive in their own scope,
      // so this does not hide that collision.
      if (scope.find(member.name) != &member) {
        continue;
      }
      vars.push_back(&member.as<VariableSymbol>());
    } else if (member.kind == SymbolKind::StatementBlock) {
      functionVariables(member.as<StatementBlockSymbol>(), vars);
    }
  }
}

void StatementVisitor::inlineCallsOf(const Expression &expr) {
  auto calls = collectUserCalls(expr);

  // every call site reads the function's single return variable, so two calls
  // of the same function are sound only when one nests in the other's
  // arguments -- independent calls would overwrite each other's result
  for (size_t i = 0; i < calls.size(); ++i) {
    for (size_t j = i + 1; j < calls.size(); ++j) {
      if (std::get<const SubroutineSymbol *>(calls[i]->subroutine) !=
          std::get<const SubroutineSymbol *>(calls[j]->subroutine)) {
        continue;
      }
      auto inner = collectUserCalls(*calls[j]);
      if (std::find(inner.begin(), inner.end(), calls[i]) == inner.end()) {
        throw UnsupportedExceptionVS(
            "two independent calls of the same function in one statement", sm,
            calls[j]->sourceRange.start());
      }
    }
  }

  for (auto *call : calls) {
    expandCall(*call);
  }
}

void StatementVisitor::checkCallSite(const CallExpression &call,
                                    const SubroutineSymbol &sub) {
  auto location = call.sourceRange.start();
  bool isTask = sub.subroutineKind == SubroutineKind::Task;
  if (!isTask && sub.subroutineKind != SubroutineKind::Function) {
    throw UnsupportedExceptionVS(
        "call to a subroutine that is neither a function nor a task", sm,
        location);
  }
  if (activeInlines.contains(&sub)) {
    throw UnsupportedExceptionVS("recursive subroutine call", sm, location);
  }

  // Expanding a call runs the body in the instance that declares it (expandCall
  // swaps the scope there), so both the subroutine frame and the
  // body's own module-level references resolve against a real instance. A
  // subroutine declared in a package or the compilation unit has no such scope
  // and no flat name.
  if (!declaringInstanceBody(sub)) {
    throw UnsupportedExceptionVS(
        "call to a subroutine declared outside any module instance", sm,
        location);
  }

  // Inlining gives every call site one shared module-level frame, which is what
  // a static subroutine has. An automatic one gets a fresh frame per
  // invocation, and two invocations can overlap precisely when the body can
  // block, so only a task reaches this.
  if (sub.defaultLifetime == VariableLifetime::Automatic && bodyCanBlock(sub)) {
    throw UnsupportedExceptionVS(
        "timing control in an automatic task", sm, location);
  }

  auto formals = sub.getArguments();
  auto args = call.arguments();
  if (formals.size() != args.size()) {
    // an unbound formal would silently keep the previous expansion's value
    throw UnsupportedExceptionVS(
        "subroutine call whose argument count does not match its declaration",
        sm, location);
  }
  for (size_t i = 0; i < formals.size(); ++i) {
    auto direction = formals[i]->direction;
    if (direction == ArgumentDirection::In) {
      continue;
    }
    if (!isTask) {
      // a function's copy-out would land at the hoist point, before the
      // statement that reads the return value rather than inside it
      throw UnsupportedExceptionVS("non-input function argument", sm, location);
    }
    if (!copiesOut(direction)) {
      // `ref` is not copy-in/copy-out at all: the body writes the actual
      // through an alias, which the inlined frame is not
      throw UnsupportedExceptionVS("ref task argument", sm, location);
    }
    if (visitor.isDynamicUnpackedWrite(actualLValue(*args[i]))) {
      // needs visitAssignment's guarded per-element expansion, which has no
      // form here: the copy-out RHS is the formal, not the actual's index
      throw UnsupportedExceptionVS(
          "dynamic unpacked-array index as a task output argument", sm,
          location);
    }
  }
}

void StatementVisitor::expandCall(const CallExpression &call) {
  auto *sub = std::get<const SubroutineSymbol *>(call.subroutine);
  checkCallSite(call, *sub);
  activeInlines.insert(sub);

  // the frame is the declaring instance's; the copy-in
  // and copy-out expressions around it are the caller's, and stay in the
  // caller's scope
  auto openAssign = [&](std::string_view name) {
    out << "( := " << subroutineVarNameVS(*sub, name) << ' ';
    ++visitor.positions;
  };

  auto formals = sub->getArguments();
  auto args = call.arguments();
  // LRM 13.5.1 copy-in: an input formal takes the argument expression, an
  // inout formal the actual read as an rvalue, an output formal nothing
  for (size_t i = 0; i < formals.size(); ++i) {
    if (formals[i]->direction == ArgumentDirection::Out) {
      continue;
    }
    const Expression &source = formals[i]->direction == ArgumentDirection::InOut
                                   ? actualLValue(*args[i])
                                   : *args[i];
    openAssign(formals[i]->name);
    visitor.markInertCasts(source);
    visitor.visit(source);
    out << ") ";
  }

  // automatic locals/return var reset to x before the body runs (statics keep
  // their value)
  if (sub->defaultLifetime == VariableLifetime::Automatic) {
    std::vector<const VariableSymbol *> vars;
    functionVariables(*sub, vars);
    for (auto *v : vars) {
      // a copied-in formal is about to be overwritten anyway; an output
      // formal is not, so it needs the reset like any other local
      if (v->kind == SymbolKind::FormalArgument &&
          v->as<FormalArgumentSymbol>().direction != ArgumentDirection::Out) {
        continue;
      }
      // an unpacked array local is one frame name per element, so its reset
      // is one assignment per element, over the same odometer the
      // declaration was named with, or the two would disagree
      std::vector<slang::ConstantRange> dims;
      auto *elem = unpackedDimsVS(v->getType(), dims);
      if (dims.empty()) {
        openAssign(v->name);
        visitor.emitUnknownValue(v->getType());
        out << ") ";
        continue;
      }
      std::vector<std::string> names;
      unpackedElemNamesVS(v->name, dims, names);
      for (auto &name : names) {
        openAssign(name);
        visitor.emitUnknownValue(*elem);
        out << ") ";
      }
    }
  }

  auto *savedSubroutine = currentSubroutine;
  bool savedSuppress = visitor.suppressAssignFlags;
  currentSubroutine = sub;
  visitor.suppressAssignFlags = true;
  {
    // The body reads and writes the *declaring* scope's state, through that
    // instance's port connections: `n.incr(1)` assigns `nest`'s `r`, which is a
    // port and so resolves to the caller's `acc` only through its port. Taken
    // from the subroutine's own parent chain, so a subroutine declared inside a
    // generate block runs under that block's segments too, the ones its frame
    // was declared with.
    ScopeSwapVS swapped(scope, enclosingScopeVS(sub->getParentScope()));
    visit(sub->getBody());
  }
  currentSubroutine = savedSubroutine;
  visitor.suppressAssignFlags = savedSuppress;

  // LRM 13.5.1 copy-out, after the body and outside the suppression: these
  // writes target the *caller's* names, so they are drivers of the enclosing
  // block like any other assignment it makes
  for (size_t i = 0; i < formals.size(); ++i) {
    if (!copiesOut(formals[i]->direction)) {
      continue;
    }
    auto &actual = actualLValue(*args[i]);
    visitor.recordDriver(actual);
    out << "( := ";
    ++visitor.positions;
    visitor.markInertCasts(actual);
    {
      ModeGuardVS target(visitor.lvalueContext, true);
      visitor.visit(actual);
    }
    out << subroutineVarNameVS(*sub, formals[i]->name) << ' ';
    out << ") ";
  }
  activeInlines.erase(sub);
}
