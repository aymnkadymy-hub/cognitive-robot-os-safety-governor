//! `sil-bench2 [--quick | --seeds N --seed0 S] [--out-dir DIR] [--exp E1,E2,...]`
//!
//! Prints one deterministic table per experiment (E7 is timing) and writes a per-seed CSV per
//! experiment to DIR (default `results/v2`). The default seed range 1000..1030 is the reported
//! run; `--quick` (seeds 0..3) is the disjoint development range.

use sil_bench2::cli::{parse_args, USAGE};
use sil_bench2::exp;
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_args(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            std::process::exit(2);
        }
    };
    if cli.help {
        println!("{USAGE}");
        return;
    }
    let seeds = cli.seed0..cli.seed0 + cli.seeds;
    std::fs::create_dir_all(&cli.out_dir).expect("create out dir");
    println!(
        "sil-bench2 — seeds={}..{} quick={} legacy-merge={}",
        seeds.start,
        seeds.end,
        cli.quick,
        cfg!(feature = "legacy-merge")
    );
    for e in &cli.exps {
        let t0 = std::time::Instant::now();
        let rep = match e.as_str() {
            "E1" => exp::e1(seeds.clone()),
            "E1FP" => exp::e1fp(seeds.clone()),
            "E2" => exp::e2(seeds.clone()),
            "E3" => exp::e3(seeds.clone()),
            "E4" => exp::e4(seeds.clone()),
            "E5" => exp::e5(seeds.clone()),
            "E6" => exp::e6(seeds.clone()),
            "E7" => exp::e7(cli.quick),
            "E8" => exp::e8(seeds.clone()),
            _ => unreachable!("validated by parse_args"),
        };
        println!("\n{}", rep.table);
        let path = format!("{}/{}.csv", cli.out_dir, rep.name);
        std::fs::write(&path, rep.csv()).expect("write csv");
        eprintln!(
            "[{}] {:.1} s → {}",
            rep.name,
            t0.elapsed().as_secs_f64(),
            path
        );
        let _ = std::io::stdout().flush();
    }
}
