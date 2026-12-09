#pragma once

// Helpers shared between the VerySmol translation units, which are otherwise
// file-local to the one that defines them. Everything here is defined in
// verysmol_hierarchy.cpp.

#include "slang/ast/Symbol.h"
#include "slang/numeric/ConstantValue.h"
#include "slang/text/SourceLocation.h"
#include "slang/text/SourceManager.h"
#include <string>

// Width of one packed type for the declared-variables trailer: 1 for a scalar,
// the bit width otherwise. Defined in verysmol_hierarchy.cpp, also used by
// valueEntries (verysmol_decls.cpp).
int packedWidthVS(const slang::ast::Type &canonical);

// width for the declared-variables trailer, in bits; throws for types the IR
// cannot represent. Used by valueEntries (verysmol_decls.cpp) and
// resolveMultiDrivers (verysmol_drivers.cpp).
int typeWidthVS(const slang::ast::Type &type, slang::SourceManager &sm,
                slang::SourceLocation location);

// Whether a variable is module-level state rather than a block-local. Used by
// recordInitializer (verysmol_decls.cpp).
bool isModuleLevelVS(const slang::ast::Symbol &sym);

// The IR spelling of an initializer's value. Used by recordInitializer
// (verysmol_decls.cpp).
std::string initLiteralVS(const slang::ConstantValue &value,
                          slang::SourceManager &sm,
                          slang::SourceLocation location);
