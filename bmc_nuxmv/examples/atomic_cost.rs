//! Report the composed-atomic-chain size of a VS IR file without encoding it:
//! `Model::build` works out the chain's shape, and it is the shape, not the
//! emitted bytes, that `$BMC_MAX_ATOMIC` is set against.
//!
//! ```sh
//! cargo build --release --example atomic_cost
//! ./target/release/examples/atomic_cost f.vs
//! ```
//!
//! Prints one tab-separated row per process carrying an `( atomic … )` set,
//! largest first, and nothing at all for a design with no set:
//!
//! ```text
//! proc  stages  positions  edges  def_rails  phi_rails  exits  rails  cost
//! ```
//!
//! Every column but `stages` is a term of `atomic_chain_cost`; `stages` is the
//! run's depth, which nothing unrolls to. The ceiling never applies here, so a
//! file the encoder refuses can still be sized up, which is how the default was
//! chosen. A `cost` printed as `>=n` means the analysis stopped short of
//! counting the φ sites (`AtomicChain::capped`): `n` is a true lower bound, and
//! that chain cannot be encoded at any budget.

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("usage: atomic_cost file.vs");
        std::process::exit(2);
    };
    let src = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("atomic_cost: cannot read {path}: {e}");
            std::process::exit(2);
        }
    };
    let design = match bmc_nuxmv::check(&src) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("atomic_cost: {e:?}");
            std::process::exit(2);
        }
    };
    match bmc_nuxmv::encode::atomic_chain_sizes(&design) {
        Ok(mut sizes) => {
            sizes.sort_by_key(|s| std::cmp::Reverse(s.cost));
            for s in sizes {
                println!(
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    s.proc,
                    s.stages,
                    s.positions,
                    s.edges,
                    s.def_rails,
                    s.phi_rails,
                    s.exits,
                    s.rails,
                    if s.capped {
                        format!(">={}", s.cost)
                    } else {
                        s.cost.to_string()
                    }
                );
            }
        }
        Err(e) => {
            eprintln!("atomic_cost: {e}");
            std::process::exit(2);
        }
    }
}
