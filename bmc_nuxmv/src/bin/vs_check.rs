//! `vs_check`: grammar+AST conformance checker for emitted VS IR.
//!
//! Reads a file (first arg) or stdin, runs it through `bmc_nuxmv::check`
//! (pest parse + typed-AST construction), and exits 0 on success or 1 with the
//! error on stderr. This is what `sv2vs/scripts/regression_golden.sh`'s
//! layer-2 sweep shells every passing translation through: a pass here is
//! parse+build only, not full consistency; see `bmc_nuxmv::warnings`
//! for the AST-level defects it also prints (to stderr, exit code untouched).

use std::io::Read;
use std::process::ExitCode;

use bmc_nuxmv::{ParseError, check};

fn main() -> ExitCode {
    let mut input = String::new();
    match std::env::args().nth(1) {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(s) => input = s,
            Err(e) => {
                eprintln!("vs_check: cannot read {path}: {e}");
                return ExitCode::FAILURE;
            }
        },
        None => {
            if let Err(e) = std::io::stdin().read_to_string(&mut input) {
                eprintln!("vs_check: cannot read stdin: {e}");
                return ExitCode::FAILURE;
            }
        }
    }

    match check(&input) {
        Ok(design) => {
            for w in bmc_nuxmv::warnings::warnings(&design) {
                eprintln!("warning: {w}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            // pest's Display gives the line/column caret; Debug covers the AST-side variants.
            match e {
                ParseError::PestError(pe) => eprintln!("{pe}"),
                other => eprintln!("{other:?}"),
            }
            ExitCode::FAILURE
        }
    }
}
