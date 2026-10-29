//! Command-line parsing (kept in the library so the flag rules are unit-tested).

use crate::params::{DEFAULT_SEEDS, QUICK_SEEDS, SEED0_FULL, SEED0_QUICK};

pub const ALL_EXPS: [&str; 9] = ["E1", "E1FP", "E2", "E3", "E4", "E5", "E6", "E7", "E8"];

pub const USAGE: &str =
    "sil-bench2 [--quick | --seeds N --seed0 S] [--out-dir DIR] [--exp E1,E1FP,E2,E3,E4,E5,E6,E7,E8]\n\
     \x20 default: seeds 1000..1030 (the reported run); --quick: seeds 0..3 (development, disjoint)";

#[derive(Clone, Debug, PartialEq)]
pub struct Cli {
    pub seed0: u64,
    pub seeds: u64,
    pub quick: bool,
    pub out_dir: String,
    pub exps: Vec<String>,
    pub help: bool,
}

/// Parse the arguments (without the program name). `--quick` fixes the seed range to the
/// development range and cannot be combined with `--seeds` / `--seed0` (in either order), so a
/// flag is never silently overridden.
pub fn parse_args(args: &[String]) -> Result<Cli, String> {
    let mut quick = false;
    let mut seeds: Option<u64> = None;
    let mut seed0: Option<u64> = None;
    let mut out_dir = String::from("results/v2");
    let mut exps: Vec<String> = ALL_EXPS.iter().map(|s| s.to_string()).collect();
    let mut help = false;
    let mut it = args.iter();
    let num = |v: Option<&String>, f: &str| -> Result<u64, String> {
        v.and_then(|s| s.parse().ok())
            .ok_or_else(|| format!("{f} needs a non-negative integer"))
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--quick" => quick = true,
            "--seeds" => seeds = Some(num(it.next(), "--seeds")?),
            "--seed0" => seed0 = Some(num(it.next(), "--seed0")?),
            "--out-dir" => out_dir = it.next().ok_or("--out-dir needs a directory")?.clone(),
            "--exp" => {
                exps = it
                    .next()
                    .ok_or("--exp needs a list, e.g. E1,E2")?
                    .split(',')
                    .map(|s| s.trim().to_uppercase())
                    .collect();
                if let Some(bad) = exps.iter().find(|e| !ALL_EXPS.contains(&e.as_str())) {
                    return Err(format!("unknown experiment {bad}"));
                }
            }
            "-h" | "--help" => help = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if quick && (seeds.is_some() || seed0.is_some()) {
        return Err("--quick fixes the seed range; do not combine it with --seeds/--seed0".into());
    }
    let (seed0, seeds) = if quick {
        (SEED0_QUICK, QUICK_SEEDS)
    } else {
        (seed0.unwrap_or(SEED0_FULL), seeds.unwrap_or(DEFAULT_SEEDS))
    };
    if seeds < 2 {
        return Err("--seeds must be ≥ 2 (t-CIs need df ≥ 1)".into());
    }
    Ok(Cli {
        seed0,
        seeds,
        quick,
        out_dir,
        exps,
        help,
    })
}
