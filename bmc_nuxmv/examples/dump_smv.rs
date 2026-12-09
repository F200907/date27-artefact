//! Dump the SMV a VS IR file encodes to, so nuXmv can be driven by hand.
//!
//! `vs_bmc` runs nuXmv on two models, the verdict model (`INVARSPEC !a`) and a
//! `Probe`'s, and reading engine output without knowing which one is in front
//! of you is how a `TIMEOUT` gets classified as a counterexample. This prints
//! exactly one of them.
//!
//! ```sh
//! cargo build --release --example dump_smv
//! ./target/release/examples/dump_smv f.vs > f.smv
//! printf 'go_bmc\ncheck_invar_ic3\nquit\n' > cmd.txt && nuXmv -source cmd.txt f.smv
//! ```
//!
//! `--deterministic` / `--jump-to-deadline` / `--fuse-quiescent` /
//! `--split-xz` select `EncodeOptions`;
//! `--probe-assert` / `--probe-time` select a `Probe` instead, and then the
//! `EncodeOptions` flags do not apply.

use bmc_nuxmv::encode::{EncodeOptions, Fusion, Probe, SchedOrder, TimeRule, XzMode};

fn main() {
    let mut path = None;
    let mut opts = EncodeOptions::default();
    let mut probe = None;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--deterministic" => opts.order = SchedOrder::Source,
            "--jump-to-deadline" => opts.time = TimeRule::JumpToDeadline,
            "--relative" => opts.time = TimeRule::Relative,
            "--fuse-quiescent" => opts.fuse = Fusion::Quiescent,
            "--split-xz" => opts.xz = XzMode::Split,
            "--probe-assert" => probe = Some(Probe::AssertReached),
            "--probe-time" => probe = Some(Probe::TimeAdvanced),
            other if other.starts_with("--") => {
                eprintln!("dump_smv: unknown option {other}");
                std::process::exit(2);
            }
            other => path = Some(other.to_string()),
        }
    }

    let Some(path) = path else {
        eprintln!("usage: dump_smv [--deterministic] [--jump-to-deadline|--relative] \
                   [--split-xz] [--probe-assert|--probe-time] file.vs");
        std::process::exit(2);
    };

    let ir = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {path}: {e}"));
    let design = bmc_nuxmv::check(&ir).expect("IR did not check");
    let smv = match probe {
        Some(p) => bmc_nuxmv::encode::encode_probe(&design, p),
        None => bmc_nuxmv::encode::encode_opts(&design, opts),
    }
    .expect("encode failed");
    print!("{smv}");
}
