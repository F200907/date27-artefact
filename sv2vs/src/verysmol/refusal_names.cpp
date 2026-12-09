// Construct names for refusal messages; see refusal_names.hpp for why.
#include "refusal_names.hpp"
#include "slang/ast/statements/MiscStatements.h"

using namespace slang::ast;

std::string expressionNameVS(const Expression &expr) {
  switch (expr.kind) {
  case ExpressionKind::Invalid:                     return "expression that failed to elaborate";
  case ExpressionKind::IntegerLiteral:              return "integer literal";
  case ExpressionKind::RealLiteral:                 return "real literal";
  case ExpressionKind::TimeLiteral:                 return "time literal";
  case ExpressionKind::UnbasedUnsizedIntegerLiteral:return "unbased unsized literal";
  case ExpressionKind::NullLiteral:                 return "null literal";
  case ExpressionKind::UnboundedLiteral:            return "unbounded literal `$`";
  case ExpressionKind::StringLiteral:               return "string literal";
  case ExpressionKind::NamedValue:                  return "name";
  case ExpressionKind::HierarchicalValue:           return "hierarchical name";
  case ExpressionKind::UnaryOp:                     return "unary operator";
  case ExpressionKind::BinaryOp:                    return "binary operator";
  case ExpressionKind::ConditionalOp:               return "conditional operator";
  case ExpressionKind::Inside:                      return "`inside` expression";
  case ExpressionKind::Assignment:                  return "assignment expression";
  case ExpressionKind::Concatenation:               return "concatenation";
  case ExpressionKind::Replication:                 return "replication";
  case ExpressionKind::Streaming:                   return "streaming concatenation";
  case ExpressionKind::ElementSelect:               return "element select";
  case ExpressionKind::RangeSelect:                 return "range select";
  case ExpressionKind::MemberAccess:                return "member access";
  case ExpressionKind::Call:                        return "subroutine call";
  case ExpressionKind::Conversion:                  return "cast";
  case ExpressionKind::DataType:                    return "type name in expression position";
  case ExpressionKind::TypeReference:               return "type reference";
  case ExpressionKind::ArbitrarySymbol:             return "symbol reference";
  case ExpressionKind::LValueReference:             return "lvalue reference";
  case ExpressionKind::SimpleAssignmentPattern:     return "assignment pattern";
  case ExpressionKind::StructuredAssignmentPattern: return "structured assignment pattern";
  case ExpressionKind::ReplicatedAssignmentPattern: return "replicated assignment pattern";
  case ExpressionKind::EmptyArgument:               return "omitted argument";
  case ExpressionKind::ValueRange:                  return "value range";
  case ExpressionKind::Dist:                        return "`dist` expression";
  case ExpressionKind::NewArray:                    return "dynamic-array `new`";
  case ExpressionKind::NewClass:                    return "class `new`";
  case ExpressionKind::NewCovergroup:               return "covergroup `new`";
  case ExpressionKind::CopyClass:                   return "class copy";
  case ExpressionKind::MinTypMax:                   return "min:typ:max expression";
  case ExpressionKind::ClockingEvent:               return "clocking event";
  case ExpressionKind::AssertionInstance:           return "assertion instance";
  case ExpressionKind::TaggedUnion:                 return "tagged-union expression";
  }
  return "expression";
}

std::string statementNameVS(const Statement &stmt) {
  switch (stmt.kind) {
  case StatementKind::Invalid:             return "statement that failed to elaborate";
  case StatementKind::Empty:               return "empty statement";
  case StatementKind::List:                return "statement list";
  case StatementKind::Block:               return "block";
  case StatementKind::ExpressionStatement: return "expression statement";
  case StatementKind::VariableDeclaration: return "variable declaration";
  case StatementKind::Return:              return "`return`";
  case StatementKind::Continue:            return "`continue`";
  case StatementKind::Break:               return "`break`";
  case StatementKind::Disable:             return "`disable`";
  case StatementKind::Conditional:         return "`if`";
  case StatementKind::Case:                return "`case`";
  case StatementKind::PatternCase:         return "`case ... matches`";
  case StatementKind::ForLoop:             return "`for` loop";
  case StatementKind::RepeatLoop:          return "`repeat` loop";
  case StatementKind::ForeachLoop:         return "`foreach` loop";
  case StatementKind::WhileLoop:           return "`while` loop";
  case StatementKind::DoWhileLoop:         return "`do ... while` loop";
  case StatementKind::ForeverLoop:         return "`forever` loop";
  case StatementKind::Timed:               return "timing control";
  case StatementKind::ImmediateAssertion:  return "immediate assertion";
  case StatementKind::ConcurrentAssertion: return "concurrent assertion";
  case StatementKind::DisableFork:         return "`disable fork`";
  case StatementKind::Wait:                return "`wait`";
  case StatementKind::WaitFork:            return "`wait fork`";
  case StatementKind::WaitOrder:           return "`wait_order`";
  case StatementKind::EventTrigger:        return "event trigger `->`";
  case StatementKind::RandCase:            return "`randcase`";
  case StatementKind::RandSequence:        return "`randsequence`";
  case StatementKind::ProceduralChecker:   return "checker instantiation";
  // LRM 10.6: one scope decision, four spellings. The shared prefix keeps them
  // one cause in a census over the refusal column while still naming the
  // keyword the file actually used.
  case StatementKind::ProceduralAssign:
    return stmt.as<ProceduralAssignStatement>().isForce
               ? "procedural continuous assignment (`force`)"
               : "procedural continuous assignment (`assign`)";
  case StatementKind::ProceduralDeassign:
    return stmt.as<ProceduralDeassignStatement>().isRelease
               ? "procedural continuous assignment (`release`)"
               : "procedural continuous assignment (`deassign`)";
  }
  return "statement";
}

const char *timingControlNameVS(TimingControlKind kind) {
  switch (kind) {
  case TimingControlKind::Invalid:        return "timing control that failed to elaborate";
  case TimingControlKind::Delay:          return "delay control";
  case TimingControlKind::SignalEvent:    return "event control";
  case TimingControlKind::EventList:      return "event list";
  case TimingControlKind::ImplicitEvent:  return "`@(*)`";
  case TimingControlKind::RepeatedEvent:  return "`repeat (n) @(...)` event control";
  case TimingControlKind::Delay3:         return "rise/fall/turn-off delay";
  case TimingControlKind::OneStepDelay:   return "`#1step` delay";
  case TimingControlKind::CycleDelay:     return "`##n` cycle delay";
  case TimingControlKind::BlockEventList: return "block event control";
  }
  return "timing control";
}
