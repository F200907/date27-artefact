#include "exceptions.hpp"
#include <algorithm>
#include <sstream>

UnsupportedExceptionVS::UnsupportedExceptionVS(std::string_view reason,
                                               slang::SourceManager &sm,
                                               slang::SourceLocation location) {
  // keep errors to a single stderr line so regression logs stay parseable
  std::string what(reason);
  std::replace(what.begin(), what.end(), '\n', ' ');

  std::ostringstream os;
  os << what << " (" << sm.getFileName(location) << '#'
     << sm.getLineNumber(location) << ':' << sm.getColumnNumber(location)
     << ')';
  msg = os.str();
}

const char *UnsupportedExceptionVS::what() const noexcept {
  return msg.c_str();
}
