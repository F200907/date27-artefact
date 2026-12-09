#pragma once

#include "slang/text/SourceLocation.h"
#include "slang/text/SourceManager.h"
#include <exception>
#include <string>
#include <string_view>

// The one translation error. `reason` names the source construct that was
// refused, suffixed with the source location, on a single line.
//
// Text, not "anything streamable": the constructor used to take a slang enum
// as readily as a string, and half the corpus's refusals came back naming an
// AST node kind (`FloatingType`, `ProceduralAssign`) rather than what the file
// contains. See refusal_names.hpp for the construct names.
class UnsupportedExceptionVS : public std::exception {
protected:
  std::string msg;

public:
  UnsupportedExceptionVS(std::string_view reason, slang::SourceManager &sm,
                         slang::SourceLocation location);
  const char *what() const noexcept override;
};

// A for-loop outside the canonical form (constant init, step and bound). Loops
// are unrolled at translation time, so a non-statically-known trip count has no
// IR form. `reason` names the leg that was not canonical.
class InvalidLoopExceptionVS : public UnsupportedExceptionVS {
public:
  InvalidLoopExceptionVS(const std::string &reason, slang::SourceManager &sm,
                         slang::SourceLocation location)
      : UnsupportedExceptionVS("invalid loop: " + reason, sm, location) {}
};

// A `for` header that is shaped like a canonical loop but whose init, bound or
// step is only known at run time, so the fold cannot start. The one loop
// failure that is not a refusal: `StatementVisitor::visitForLoop` answers it
// with the bounded unrolling instead. It stays an exception so that a caller
// which ever stops handling it fails loudly rather than emitting an unguarded
// loop.
class RunTimeLoopExceptionVS : public InvalidLoopExceptionVS {
public:
  RunTimeLoopExceptionVS(const std::string &reason, slang::SourceManager &sm,
                         slang::SourceLocation location)
      : InvalidLoopExceptionVS(reason, sm, location) {}
};
