#pragma once

#include <iostream>

#if defined(_WIN32)
#include <io.h>
#define ISATTY _isatty
#define FILENO _fileno
#else
#include <unistd.h>
#define ISATTY isatty
#define FILENO fileno
#endif

namespace Color {

static bool isTTY = ISATTY(FILENO(stdout));

struct Code {
  const char *ansi;
};

inline std::ostream &operator<<(std::ostream &os, const Code &c) {
  if (isTTY)
    os << c.ansi;
  return os;
}

static const Code Reset{"\033[0m"};
static const Code Bold{"\033[1m"};
static const Code Dim{"\033[2m"};
static const Code Underline{"\033[4m"};

static const Code Black{"\033[30m"};
static const Code Red{"\033[31m"};
static const Code Green{"\033[32m"};
static const Code Yellow{"\033[33m"};
static const Code Blue{"\033[34m"};
static const Code Magenta{"\033[35m"};
static const Code Cyan{"\033[36m"};
static const Code White{"\033[37m"};

static const Code BgBlack{"\033[40m"};
static const Code BgRed{"\033[41m"};
static const Code BgGreen{"\033[42m"};
static const Code BgYellow{"\033[43m"};
static const Code BgBlue{"\033[44m"};
static const Code BgMagenta{"\033[45m"};
static const Code BgCyan{"\033[46m"};
static const Code BgWhite{"\033[47m"};

static const Code ClearLine{"\033[2K"};
static const Code Home{"\r"};
static const Code Up{"\033[1A"};

} // namespace Color
