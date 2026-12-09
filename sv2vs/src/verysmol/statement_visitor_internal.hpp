#pragma once

// Helpers shared between the StatementVisitor translation units, which are
// otherwise file-local to the one that defines them.

#include "slang/ast/symbols/SubroutineSymbols.h"

// Whether any formal of the subroutine is copied back to its actual at return
// (LRM 13.5.1). Defined in stmt_subroutines.cpp, also used by visitReturn
// (stmt_loops.cpp).
bool hasCopyOutArguments(const slang::ast::SubroutineSymbol &sub);
