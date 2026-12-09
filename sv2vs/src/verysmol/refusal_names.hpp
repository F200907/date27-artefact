#pragma once
#include "slang/ast/Expression.h"
#include "slang/ast/Statement.h"
#include "slang/ast/TimingControl.h"
#include <string>

// The source construct behind a refusal.
//
// A message built from a slang enum name (`FloatingType`, `ProceduralAssign`)
// names an internal node kind rather than what the file contains, and spells
// one feature differently at each throw site that reaches it, so a census over
// the refusal column counts one cause several times. Every refusal names the
// construct instead; a caller composes the context around it
// (`... as a gate terminal`).
//
// The tables below are exhaustive with no `default:`: a new slang kind is a
// build error, never a leaked enum name.
std::string expressionNameVS(const slang::ast::Expression &expr);
std::string statementNameVS(const slang::ast::Statement &stmt);
const char *timingControlNameVS(slang::ast::TimingControlKind kind);
