#pragma once

// Helpers shared between the ExpressionVisitor translation units, which are
// otherwise file-local to the one that defines them.

#include "slang/ast/Symbol.h"
#include "slang/ast/expressions/CallExpression.h"
#include "slang/ast/expressions/Operator.h"
#include "slang/numeric/ConstantValue.h"
#include "slang/text/SourceLocation.h"

// The three symbol kinds that are elaboration-time constants. Defined in
// expr_operators.cpp, also used by visitNamedValue and visitHierarchicalValue
// (expr_select.cpp).
bool isElaborationConstantVS(const slang::ast::Symbol &symbol);

// The already-elaborated value of one of those symbols. Defined in
// expr_operators.cpp, also used by visitHierarchicalValue (expr_select.cpp).
const slang::ConstantValue &
elaborationConstantOfVS(const slang::ast::Symbol &symbol,
                        slang::SourceRange range);

// The IR token for a binary operator. Defined in expr_operators.cpp, also used
// by visitBinaryOp (expr_select.cpp).
const char *binaryOpToken(slang::ast::BinaryOperator op);

// The source spelling of a binary operator binaryOpToken has no token for, for
// the refusal message. Defined in expr_operators.cpp, also used by
// visitBinaryOp (expr_select.cpp).
const char *binaryOpNameVS(slang::ast::BinaryOperator op);

// The signed reading of the heads that have one. Defined in
// expr_operators.cpp, also used by visitBinaryOp (expr_select.cpp).
const char *signedBinaryOpTokenVS(slang::ast::BinaryOperator op);

// The IR token for a unary operator. Defined in expr_operators.cpp, also used
// by visitUnaryOp (expr_select.cpp).
const char *unaryOpToken(slang::ast::UnaryOperator op);

// Whether a folded operand's sign bit is known clear. Defined in
// expr_width.cpp, also used by visitBinaryOp (expr_select.cpp).
bool signBitIsClearVS(const slang::ConstantValue &value);

// Whether a binary op reads its operands' bits as a magnitude. Defined in
// expr_width.cpp, also used by visitBinaryOp (expr_select.cpp).
bool isMagnitudeSensitiveOpVS(slang::ast::BinaryOperator op);

// Whether the call is a $signed/$unsigned cast. Defined in expr_width.cpp,
// also used by visitCall (expr_calls.cpp).
bool isSignedCastCallVS(const slang::ast::CallExpression &call);

// Whether a wider computation is observable through this binary op. Defined in
// expr_width.cpp, also used by visitBinaryOp (expr_select.cpp).
bool isWidthSensitiveBinaryOpVS(slang::ast::BinaryOperator op);

// The unary counterpart. Defined in expr_width.cpp, also used by visitUnaryOp
// (expr_select.cpp).
bool isWidthSensitiveUnaryOpVS(slang::ast::UnaryOperator op);
