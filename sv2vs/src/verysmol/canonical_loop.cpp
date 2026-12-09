#include "canonical_loop.hpp"
#include "../logger.hpp"
#include "exceptions.hpp"
#include "slang/ast/ASTVisitor.h"
#include "slang/ast/EvalContext.h"
#include "slang/ast/Expression.h"
#include "slang/ast/expressions/AssignmentExpressions.h"
#include "slang/ast/expressions/ConversionExpression.h"
#include "slang/ast/expressions/MiscExpressions.h"
#include "slang/ast/expressions/OperatorExpressions.h"
#include "slang/ast/symbols/ValueSymbol.h"
#include "slang/ast/types/Type.h"
#include "slang/numeric/SVInt.h"
#include "slang/text/SourceManager.h"
#include <string>

#define LOG_WARN LOG(Warn) << "[ForLoop] "
// A leg that only evaluates at run time is *handled* -- visitForLoop answers
// it with the bounded unrolling -- so it must not write to stderr: the corpus
// scripts read "exit 0 and empty stderr" as the pass criterion.
#define LOG_INFO LOG(Verbose) << "[ForLoop] "

#define CAST(var, base, type)                                                  \
  auto var = base.as_if<type>();                                               \
  do {                                                                         \
    if (!var) {                                                                \
      LOG_WARN << "expected kind for " #type " got: " << base.kind             \
               << std::endl;                                                   \
                                                                               \
      throw InvalidLoopExceptionVS("header leg is not a " #type, sm,             \
                                   base.sourceRange.start());              \
    }                                                                          \
  } while (0)

// Peel any implicit width/sign Conversion wrappers slang inserts around the
// name a leg is required to mention. Only the identity check below looks
// through these; the legs themselves are evaluated whole, conversions included,
// because those conversions are the source's own widths.
static const Expression &stripConversions(const Expression &expr) {
  const Expression *e = &expr;
  while (e->kind == slang::ast::ExpressionKind::Conversion) {
    e = &e->as<ConversionExpression>().operand();
  }
  return *e;
}

// The three legs of a `for` header are parsed from three separate expressions,
// and nothing in the language ties them together: `for (i = 0; j < 3; k = k+1)`
// is legal and names a different variable in each. Unrolling folds the
// initializer's variable, so every other leg has to be checked to name it,
// which also refuses the mirrored bound `3 > i`.
static void requireLoopVariable(const Expression &expression,
                                const ValueSymbol &variable, const char *leg,
                                slang::SourceManager &sm) {
  const Expression &e = stripConversions(expression);
  auto *named = e.as_if<NamedValueExpression>();
  if (!named || &named->symbol != &variable) {
    std::string msg = std::string(leg) + " does not name the loop variable";
    LOG_WARN << msg << " '" << variable.name << "'" << std::endl;
    throw UnsupportedExceptionVS(msg, sm, e.sourceRange.start());
  }
}

static const ValueSymbol &parseLoopVar(const Expression &expression,
                                       slang::SourceManager &sm) {
  CAST(assign, expression, AssignmentExpression);
  CAST(inductionVar, assign->left(), NamedValueExpression);
  return inductionVar->symbol;
}

// The expression the initialization leg gives the loop variable, in whichever
// of slang's two header shapes this loop used: `for (i = 0; …)` leaves an
// assignment in `initializers`, while `for (integer i = 0; …)` declares the
// variable in `loopVars` and leaves `initializers` empty. Both fold identically
// from here on.
static const Expression *initializerExpression(const ForLoopStatement &loop) {
  if (!loop.loopVars.empty()) {
    return loop.loopVars.front()->getInitializer();
  }
  auto *assign = loop.initializers[0]->as_if<AssignmentExpression>();
  return assign ? &assign->right() : nullptr;
}

// The variable's value on entry, in the variable's own type: the fold binds it
// as a local, and slang requires a local's width to be the symbol's.
static slang::ConstantValue parseInitializer(const ForLoopStatement &loop,
                                             const ValueSymbol &variable,
                                             slang::SourceManager &sm) {
  // `for (integer i; i < 3; …)` declares the variable without a value, so
  // there is no initial value to fold and the unroll cannot start.
  const Expression *init = initializerExpression(loop);
  if (!init) {
    LOG_WARN << "loop has no initial value" << std::endl;
    throw InvalidLoopExceptionVS(
        "loop variable is declared without an initial value", sm,
        loop.sourceRange.start());
  }
  EvalContext ctx(variable);
  auto constant = init->eval(ctx);
  if (!constant.isInteger()) {
    LOG_INFO << "loop is not initialized by constant" << std::endl;
    throw RunTimeLoopExceptionVS("initial value is not a constant", sm,
                                 init->sourceRange.start());
  }
  return variable.getType().coerceValue(constant);
}

// The step leg, checked only for the one structural property the fold needs:
// that it writes the loop variable. What it writes is left to the evaluator, so
// `i = i + 1` and `a = (a << 1) | 1` are the same kind of loop.
static const Expression &stepExpression(const ForLoopStatement &loop,
                                        const ValueSymbol &variable,
                                        slang::SourceManager &sm) {
  const Expression &expression = *loop.steps[0];
  CAST(assign, expression, AssignmentExpression);
  requireLoopVariable(assign->left(), variable, "loop step", sm);
  return expression;
}

// The bound leg, checked the same way: a comparison against the loop variable.
// The operator is evaluated, not reimplemented, so `!==` keeps its x/z
// semantics and a signed `<` keeps its sign.
static const Expression &stopExpression(const ForLoopStatement &loop,
                                        const ValueSymbol &variable,
                                        slang::SourceManager &sm) {
  const Expression &expression = *loop.stopExpr;
  CAST(binary, expression, BinaryExpression);
  requireLoopVariable(binary->left(), variable, "loop bound", sm);
  return expression;
}

// The sole loop variable, after checking the header arity every leg parser
// below indexes into. Also the one place the two header shapes are told apart:
// exactly one of `loopVars` and `initializers` is populated.
static const ValueSymbol &soleLoopVariable(const ForLoopStatement &loop,
                                           slang::SourceManager &sm) {
  if (loop.steps.size() != 1 || !loop.stopExpr) {
    throw InvalidLoopExceptionVS("header is not (init; bound; step)", sm,
                                 loop.sourceRange.start());
  }
  if (!loop.loopVars.empty()) {
    if (loop.loopVars.size() != 1) {
      throw InvalidLoopExceptionVS("header is not (init; bound; step)", sm,
                                 loop.sourceRange.start());
    }
    return *loop.loopVars.front();
  }
  if (loop.initializers.size() != 1) {
    throw InvalidLoopExceptionVS("header is not (init; bound; step)", sm,
                                 loop.sourceRange.start());
  }
  return parseLoopVar(*loop.initializers[0], sm);
}

// A non-integral loop variable has no value the IR can write. `real` is the
// only shape that reaches here, and it is out of subset whatever the header
// does with it.
static const ValueSymbol &requireIntegral(const ValueSymbol &variable,
                                          slang::SourceManager &sm) {
  if (!variable.getType().isIntegral()) {
    LOG_WARN << "loop variable type " << variable.getType().toString()
             << std::endl;
    throw InvalidLoopExceptionVS("loop variable is not an integral type", sm,
                                 variable.location);
  }
  return variable;
}

CanonicalLoop::CanonicalLoop(const ForLoopStatement &loop,
                             slang::SourceManager &sm)
    : loopVariable(requireIntegral(soleLoopVariable(loop, sm), sm)),
      // passing the variable into the other two legs is what makes them one
      // loop rather than three independent expressions
      stepExpr(stepExpression(loop, loopVariable, sm)),
      stopExpr(stopExpression(loop, loopVariable, sm)), sm(sm),
      loopLocation(loop.sourceRange.start()), evalCtx(loopVariable),
      initialValue(parseInitializer(loop, loopVariable, sm)),
      variableWidth(loopVariable.getType().getBitWidth()) {}

// Run the header to exhaustion, with the loop variable bound to its current
// value, and record what it takes. A body that writes the loop variable is
// refused (checkFoldableLoopVariableVS), so the whole trip count is known
// before a single iteration is emitted, and the cap can throw without having
// built any IR first.
void CanonicalLoop::fold() {
  folded = true;
  evalCtx.createLocal(&loopVariable, initialValue);
  // the binding is the fold's whole state, and a leg is free to evaluate a
  // constant function call, which pushes a frame of its own: read it back
  // rather than holding a pointer across an eval
  auto current = [&]() -> const slang::SVInt & {
    const slang::ConstantValue *value = evalCtx.findLocal(&loopVariable);
    if (!value || !value->isInteger()) {
      LOG_WARN << "loop variable lost its binding" << std::endl;
      throw InvalidLoopExceptionVS("loop variable does not hold an integer", sm,
                                   loopLocation);
    }
    return value->integer();
  };
  while (true) {
    slang::ConstantValue keepGoing = stopExpr.eval(evalCtx);
    if (!keepGoing) {
      LOG_INFO << "loop bound does not evaluate" << std::endl;
      throw RunTimeLoopExceptionVS("bound is not a constant", sm,
                                   stopExpr.sourceRange.start());
    }
    // 12.7.1 step b): a bound that is false exits the loop, and one that
    // "evaluates to an unknown or high-impedance value shall be treated as
    // zero" -- so x/z is the same zero iterations an unsatisfied bound gives
    if (!keepGoing.isTrue()) {
      break;
    }
    if (values.size() == maxTripCountVS) {
      LOG_WARN << "loop exceeds the trip count cap" << std::endl;
      throw InvalidLoopExceptionVS(
          "trip count exceeds " + std::to_string(maxTripCountVS) +
              " iterations",
          sm, loopLocation);
    }
    values.push_back(current());
    if (!stepExpr.eval(evalCtx)) {
      LOG_INFO << "loop step does not evaluate" << std::endl;
      throw RunTimeLoopExceptionVS("step is not a constant", sm,
                                   stepExpr.sourceRange.start());
    }
  }
  exitValue = current();
}

void CanonicalLoop::initialize() {
  if (!folded) {
    fold();
  }
  index = 0;
}

void CanonicalLoop::step() { ++index; }

bool CanonicalLoop::stopCondition() { return index < values.size(); }

slang::SVInt CanonicalLoop::getLoopValue() {
  const slang::SVInt &value = index < values.size() ? values[index] : exitValue;
  return value.resize(variableWidth);
}

const ValueSymbol &CanonicalLoop::getVariable() { return loopVariable; }

const ValueSymbol *inductionVariableOfVS(const ForLoopStatement &loop) {
  if (!loop.loopVars.empty()) {
    return loop.loopVars.front();
  }
  if (loop.initializers.size() != 1) {
    return nullptr;
  }
  auto *assign = loop.initializers[0]->as_if<AssignmentExpression>();
  if (!assign) {
    return nullptr;
  }
  auto *named = assign->left().as_if<NamedValueExpression>();
  return named ? &named->symbol : nullptr;
}

namespace {
// Whether an expression's target (through selects and conversions) is `target`.
bool namesVS(const Expression &expr, const ValueSymbol &target) {
  return expr.getSymbolReference() == &target;
}

// A write to the loop variable inside the body, whose effect on the trip count
// the unroller computed without, and a nested loop over the same variable,
// which would leave its own exit value where the outer fold expects the outer
// one.
struct BodyWriteScan : public ASTVisitor<BodyWriteScan, VisitFlags::AllGood> {
  const ValueSymbol &target;
  const Expression *write = nullptr;
  const ForLoopStatement *nested = nullptr;

  explicit BodyWriteScan(const ValueSymbol &target) : target(target) {}

  void handle(const ForLoopStatement &loop) {
    if (inductionVariableOfVS(loop) == &target) {
      if (!nested) {
        nested = &loop;
      }
      return;
    }
    visitDefault(loop);
  }
  void handle(const AssignmentExpression &assign) {
    if (!write && namesVS(assign.left(), target)) {
      write = &assign;
    }
    visitDefault(assign);
  }
  void handle(const UnaryExpression &unary) {
    switch (unary.op) {
    case UnaryOperator::Preincrement:
    case UnaryOperator::Predecrement:
    case UnaryOperator::Postincrement:
    case UnaryOperator::Postdecrement:
      if (!write && namesVS(unary.operand(), target)) {
        write = &unary;
      }
      break;
    default:
      break;
    }
    visitDefault(unary);
  }
};

} // namespace

void checkFoldableLoopVariableVS(const ForLoopStatement &loop,
                                 const ValueSymbol &variable,
                                 slang::SourceManager &sm) {
  BodyWriteScan body(variable);
  loop.body.visit(body);
  if (body.nested) {
    LOG_WARN << "nested loop over the same loop variable" << std::endl;
    throw UnsupportedExceptionVS("loop variable also drives a nested loop", sm,
                                 body.nested->sourceRange.start());
  }
  if (body.write) {
    LOG_WARN << "loop body writes the loop variable" << std::endl;
    throw UnsupportedExceptionVS("assignment to the loop variable in the loop "
                                 "body",
                                 sm, body.write->sourceRange.start());
  }
}
