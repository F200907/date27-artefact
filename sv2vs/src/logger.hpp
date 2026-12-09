#pragma once

#include "color.hpp"
#include <iostream>
#include <streambuf>

enum class LogLevel { Verbose, Output, Warn, Error, Debug };

struct LogConfig {
  bool verbose = false;
  bool output = true;
  bool warn = true;
};

inline LogConfig g_logConfig;

struct NullBuffer : std::streambuf {
  int overflow(int c) override { return c; }
};

inline NullBuffer g_nullBuffer;
inline std::ostream g_nullStream(&g_nullBuffer);

inline std::ostream &getLogStream(LogLevel level) {
  switch (level) {
  case LogLevel::Verbose:
    return g_logConfig.verbose ? std::cout : g_nullStream;

  case LogLevel::Output:
    return g_logConfig.output ? std::cout : g_nullStream;

  case LogLevel::Warn:
    return g_logConfig.warn
               ? std::cerr << Color::Yellow << "warn: " << Color::Reset
               : g_nullStream;

  case LogLevel::Debug:
    return std::cerr << Color::Magenta << "debug: " << Color::Reset;

  case LogLevel::Error:
    return std::cerr << Color::Red << "error: " << Color::Reset;
  }
  return g_nullStream;
}

#define LOG(level) getLogStream(LogLevel::level)
