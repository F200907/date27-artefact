#include "slang/ast/Compilation.h"
#include "slang/ast/Symbol.h"
#include "slang/syntax/SyntaxTree.h"

#include "color.hpp"
#include "logger.hpp"
#include "slang/diagnostics/Diagnostics.h"
#include "slang/diagnostics/DiagnosticEngine.h"
#include "slang/text/SourceManager.h"
#include "verysmol/exceptions.hpp"
#include "verysmol/verysmol.hpp"
#include <cstdlib>
#include <cstring>
#include <exception>
#include <string_view>

using namespace slang::syntax;

int main(int argc, char **argv) {
  if (argc < 2) {
    LOG(Error) << "missing input file" << std::endl;
    return EXIT_FAILURE;
  }

  std::string_view file;
  bool simulatorOrder = false;
  bool starIsComb = false;
  bool nativeLoops = false;

  int i;
  for (i = 1; i < argc; ++i) {
    if (!strcmp(argv[i], "--verbose") || !strcmp(argv[i], "-v")) {
      g_logConfig.verbose = !g_logConfig.verbose;
    } else if (!strcmp(argv[i], "--simulator-order")) {
      simulatorOrder = true;
    } else if (!strcmp(argv[i], "--star-is-comb")) {
      starIsComb = true;
    } else if (!strcmp(argv[i], "--loops")) {
      nativeLoops = true;
    } else {
      file = std::string_view(argv[i]);
      break;
    }
  }

  auto result = SyntaxTree::fromFile(file);
  if (result) {
    auto &tree = result.value();
    auto &sm = tree->sourceManager();

    // Report every error-severity diagnostic; true if there was one. Severity
    // is slang's default for the code, so warnings (WidthTruncate,
    // SignConversion, RangeOOB, ...) stay non-fatal: they flag legal code.
    //
    // slang's own message, not the DiagCode name: a refusal reason is read
    // alongside sv2vs's own, and `DisallowedPortDefault` is as opaque there as
    // `FloatingType` was.
    slang::DiagnosticEngine engine(sm);
    auto reportErrors = [&sm, &engine](const slang::Diagnostics &diags) {
      bool any = false;
      for (auto &diag : diags) {
        if (diag.isError()) {
          any = true;
          const auto &loc = diag.location;
          LOG(Warn) << sm.getFileName(loc) << "#" << sm.getLineNumber(loc)
                    << " " << engine.formatMessage(diag) << std::endl;
        }
      }
      return any;
    };

    if (reportErrors(tree->diagnostics())) {
      LOG(Warn) << "parsing " << file << " " << Color::Red << "fail"
                << Color::Reset << std::endl;
      return EXIT_FAILURE;
    }

    LOG(Verbose) << "parsing " << file << " " << Color::Green << "success"
                 << Color::Reset << std::endl;

    // DisableInstanceCaching: without it, identical instances (e.g. array
    // elements) share one elaborated body, corrupting per-instance name
    // mangling
    slang::ast::CompilationOptions coptions;
    coptions.flags |= slang::ast::CompilationFlags::DisableInstanceCaching;
    slang::Bag bag;
    bag.set(coptions);
    slang::ast::Compilation compilation(bag);
    compilation.addSyntaxTree(tree);

    // tree->diagnostics() covers parsing only. Elaboration errors (an illegal
    // default on an output port, a `#delay` on a module instance, a
    // procedural write to a net) leave the value they attach to missing from
    // an otherwise well-formed AST, so translating anyway emits IR for a
    // design nobody wrote. getAllDiagnostics() re-reports the parse ones,
    // gated above.
    if (reportErrors(compilation.getAllDiagnostics())) {
      LOG(Warn) << "elaborating " << file << " " << Color::Red << "fail"
                << Color::Reset << std::endl;
      return EXIT_FAILURE;
    }

    LOG(Verbose) << "elaborating " << file << " " << Color::Green << "success"
                 << Color::Reset << std::endl;

    auto &root = compilation.getRoot();

    VerySmol verysmol(sm, compilation, LOG(Output));
    verysmol.star_is_comb = starIsComb;
    verysmol.loops = nativeLoops;
    try {
      verysmol.visit(root);
      // blocks are buffered, not streamed: a net's driver count, and so
      // whether its assigns name driver ghosts, is only settled here
      verysmol.finish();
    } catch (const std::exception &e) {
      LOG(Error) << e.what() << std::endl;
      return EXIT_FAILURE;
    }

    // each name here must be mangled the same way as the blocks above
    // (scopePrefixVS)
    auto emitTrailer = [](const char *label,
                          const std::vector<variable_t> &vars) {
      LOG(Output) << "( " << label << ' ';
      for (auto &v : vars) {
        LOG(Output) << scopePrefixVS(v.scope) << v.name << '[' << v.width
                    << "] ";
      }
      LOG(Output) << ")\n";
    };
    emitTrailer("inputs", verysmol.input_variables);
    emitTrailer("declared", verysmol.declared_variables);

    // ( init <var> <value> ): not emitTrailer, since init takes a bare name
    // while the two trailers above suffix each entry with [width]
    for (auto &i : verysmol.initial_values) {
      LOG(Output) << "( init " << scopePrefixVS(i.var.scope) << i.var.name
                  << ' ' << i.literal << " )\n";
    }

    // `--simulator-order`: one ( atomic <label> 1..n ) trailer per recorded
    // block/continuous-assign, n its flattened position count. atomic_sets is
    // always populated; the flag only gates this loop.
    if (simulatorOrder) {
      for (auto &a : verysmol.atomic_sets) {
        if (a.positions == 0) {
          // unreachable: every accepted IR form yields >=1 position; encoder
          // rejects empty ( atomic )
          continue;
        }
        LOG(Output) << "( atomic " << a.label << ' ';
        for (size_t p = 1; p <= a.positions; ++p) {
          LOG(Output) << p << ' ';
        }
        LOG(Output) << ")\n";
      }
    }

    LOG(Output) << std::flush;
  } else {
    LOG(Error) << "could not create syntax tree for '" << file << "'"
               << std::endl;
    return EXIT_FAILURE;
  }

  return EXIT_SUCCESS;
}
