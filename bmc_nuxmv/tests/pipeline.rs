//! End-to-end smoke test: translate every `../sv2vs/golden/*.sv` and assert
//! `bmc_nuxmv::check` builds a complete typed AST from the emitted IR.
//! Does not run BMC: only checks the IR is well-formed.
//!
//! CWD is the crate root. Missing `sv2vs` is a hard failure by default; set
//! `VS_ALLOW_SV2VS_SKIP=1` to skip for Rust-only work.

use std::path::Path;
use std::process::Command;

const SV2VS: &str = "../sv2vs/build/sv2vs";
const GOLDEN_DIR: &str = "../sv2vs/golden";

#[test]
fn golden_sv_translates_and_parses() {
    if !Path::new(SV2VS).exists() {
        let allowed = std::env::var("VS_ALLOW_SV2VS_SKIP").is_ok_and(|v| v != "0");
        assert!(
            allowed,
            "{SV2VS} not built — pipeline test would be SKIPPED, which is false \
             green on the only layer that exercises real .sv input. Build it with \
             (cd ../sv2vs && ./scripts/compile.sh), or set VS_ALLOW_SV2VS_SKIP=1 \
             to explicitly skip for Rust-only work."
        );
        eprintln!(
            "note: {SV2VS} not built — pipeline test SKIPPED (VS_ALLOW_SV2VS_SKIP=1 set). \
             Build it with (cd ../sv2vs && ./scripts/compile.sh) to exercise this layer."
        );
        return;
    }

    let mut checked = 0usize;
    let mut entries: Vec<_> = std::fs::read_dir(GOLDEN_DIR)
        .expect("read golden dir")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|x| x == "sv").unwrap_or(false))
        .collect();
    entries.sort();

    assert!(
        !entries.is_empty(),
        "no golden/*.sv files found in {GOLDEN_DIR}"
    );

    for sv in &entries {
        let out = Command::new(SV2VS)
            .arg(sv)
            .output()
            .unwrap_or_else(|e| panic!("failed to run {SV2VS} on {sv:?}: {e}"));

        assert!(
            out.status.success() && out.stderr.is_empty(),
            "sv2vs failed on {sv:?}: status={:?}\nstderr:\n{}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr),
        );

        let ir = String::from_utf8_lossy(&out.stdout).into_owned();
        let result = bmc_nuxmv::check(&ir);
        assert!(
            result.is_ok(),
            "vs_check rejected IR emitted for {sv:?}:\n{:?}\n--- IR ---\n{ir}",
            result.err().unwrap(),
        );
        checked += 1;
    }

    eprintln!("pipeline: checked {checked} golden translation(s)");
}

/// A run-time index into a memory far larger than the parser's stack can
/// nest. The read used to be one conditional per entry, right-nested, so its
/// depth was the entry count: past about a thousand levels `check` overflowed
/// the stack and aborted the process, exit 134 and a core dump, which is not a
/// refusal a caller can act on. The `select`-over-concatenation form is flat,
/// so depth here is constant in the memory's size.
///
/// Deliberately not a `golden/*.sv` fixture: the property is that a large
/// memory parses, and blessing a hundred kilobytes of IR to check it would
/// cost more than it pins. A cargo test thread also has a smaller stack than
/// a binary's main thread, which makes this the sharpest place to ask.
#[test]
fn a_run_time_index_into_a_memory_deeper_than_the_stack_parses() {
    if !Path::new(SV2VS).exists() {
        eprintln!("note: {SV2VS} not built — large-memory parse test SKIPPED");
        return;
    }
    const ENTRIES: usize = 8192;
    let src = format!(
        "module top;\n\
         \x20 reg [7:0] mem[0:{}];\n\
         \x20 reg [15:0] i;\n\
         \x20 reg [7:0] o;\n\
         \x20 initial begin i = 16'd3; o = mem[i]; end\n\
         endmodule\n",
        ENTRIES - 1
    );
    let path = std::env::temp_dir().join(format!("vs_big_memory_{}.sv", std::process::id()));
    std::fs::write(&path, src).expect("write fixture");

    let out = Command::new(SV2VS)
        .arg(&path)
        .output()
        .unwrap_or_else(|e| panic!("failed to run {SV2VS}: {e}"));
    let _ = std::fs::remove_file(&path);
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "sv2vs failed on a {ENTRIES}-entry memory: status={:?}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr),
    );

    let ir = String::from_utf8_lossy(&out.stdout).into_owned();
    // The property is the depth, not the shape: a mux tree is conditionals
    // too, just `log2(entries)` of them rather than one per entry. Checking it
    // here rather than trusting the parse below is what keeps this test
    // meaningful on a machine whose stack happens to be generous.
    let mut depth = 0usize;
    let mut deepest = 0usize;
    for c in ir.chars() {
        match c {
            '(' => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    assert!(
        deepest < 100,
        "a run-time index into a {ENTRIES}-entry memory nested {deepest} deep — \
         the per-element chain is back, whatever the parser happens to \
         survive today"
    );
    let result = bmc_nuxmv::check(&ir);
    assert!(
        result.is_ok(),
        "check rejected the IR for a {ENTRIES}-entry memory: {:?}",
        result.err().unwrap(),
    );
}
