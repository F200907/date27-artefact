//! Binary-level tests for `vs_bmc`'s non-checking modes: the flags whose
//! whole contract is what lands on stdout and what the process does not do.
//!
//! `tests/bmc.rs` and `tests/e2e.rs` call the library and need nuXmv; these
//! run the built binary with `NUXMV` pointed at a path that cannot exist, so
//! a test passing here is itself the evidence that no engine was invoked.

use std::process::{Command, Stdio};

use bmc_nuxmv::encode::{EncodeOptions, SchedOrder, encode_opts};

/// One flip-flop and one assertion: enough IR to encode, small enough to
/// compare whole.
const IR: &str = "\
( block 0 ( always_ff ( event ( ( posedge top.clk ) ) ( <= top.q 1'b0 ) ) ) )
( block 1 ( always_comb ( assert ( !== top.q 1'b1 ) ) ) )
( inputs top.clk[0] )
( declared top.q[0] )";

/// Run `vs_bmc` with `args`, feeding `IR` on stdin, with `NUXMV` set to a
/// path that does not exist: any attempt to run the engine fails loudly
/// instead of quietly succeeding on a machine that has nuXmv installed.
fn run(args: &[&str]) -> (bool, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vs_bmc"))
        .args(args)
        .env("NUXMV", "/nonexistent/nuXmv")
        .env("BMC_PROGRESS", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn vs_bmc");
    use std::io::Write;
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(IR.as_bytes())
        .expect("write IR");
    let out = child.wait_with_output().expect("wait for vs_bmc");
    (
        out.status.success(),
        String::from_utf8(out.stdout).expect("utf-8 stdout"),
        String::from_utf8(out.stderr).expect("utf-8 stderr"),
    )
}

/// The printed model must be the model a run would have checked, byte for
/// byte: a dump that merely looks like SMV is evidence about nothing.
#[test]
fn emit_smv_prints_the_model_a_run_would_check() {
    let (ok, stdout, stderr) = run(&["--emit-smv"]);
    assert!(ok, "vs_bmc --emit-smv failed: {stderr}");

    let design = bmc_nuxmv::check(IR).expect("IR checks");
    let expected = encode_opts(&design, EncodeOptions::default()).expect("encode");
    assert_eq!(stdout, expected);
    assert!(stdout.contains("MODULE main"), "not an SMV module: {stdout}");
    assert!(stdout.contains("INVARSPEC"), "no property: {stdout}");
}

/// The encode-time flags still apply: `--emit-smv --deterministic` must print
/// the `<_σ`-constrained model, not the default one.
#[test]
fn emit_smv_honours_the_encode_options() {
    let (ok, stdout, stderr) = run(&["--emit-smv", "--deterministic"]);
    assert!(ok, "vs_bmc --emit-smv --deterministic failed: {stderr}");

    let design = bmc_nuxmv::check(IR).expect("IR checks");
    let expected = encode_opts(
        &design,
        EncodeOptions {
            order: SchedOrder::Source,
            ..EncodeOptions::default()
        },
    )
    .expect("encode");
    assert_eq!(stdout, expected);
    assert_ne!(
        stdout,
        encode_opts(&design, EncodeOptions::default()).expect("encode"),
        "--deterministic changed nothing"
    );
}

/// A model is a model whichever engine would consume it, but the engine
/// choice is not in the file, so `--ic3` beside `--emit-smv` has to say so
/// rather than silently print something the reader thinks is IC3-specific.
#[test]
fn emit_smv_with_ic3_prints_the_same_model_and_says_the_engine_is_not_in_it() {
    let (ok, stdout, stderr) = run(&["--emit-smv", "--ic3"]);
    assert!(ok, "vs_bmc --emit-smv --ic3 failed: {stderr}");

    let (_, plain, _) = run(&["--emit-smv"]);
    assert_eq!(stdout, plain);
    assert!(
        stderr.contains("--ic3"),
        "no note about the engine living in the command file: {stderr}"
    );
}

/// A refusal is still a refusal without an engine: bad IR must exit `2` with
/// the parse error on stderr and nothing on stdout.
#[test]
fn emit_smv_reports_bad_ir_instead_of_printing_half_a_model() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vs_bmc"))
        .args(["--emit-smv"])
        .env("NUXMV", "/nonexistent/nuXmv")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn vs_bmc");
    use std::io::Write;
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(b"( block 0 ( not-a-construct ) )")
        .expect("write IR");
    let out = child.wait_with_output().expect("wait for vs_bmc");
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty(), "printed a model for unparsable IR");
    assert!(!out.stderr.is_empty(), "silent refusal");
}
