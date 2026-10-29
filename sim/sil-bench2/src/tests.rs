//! Determinism, no-oracle-leakage and containment tests.

use crate::exp::{self, run_eps, RunOpts};
use crate::methods::{Learner, Method};
use crate::params::*;
use crate::rng::Rng;
use crate::sim::{Acc, PolicyKind, Truth};
use crate::stats::Summary;
use crate::world::Feature;
use crate::world::SeedWorld;

fn run(m: Method, seed: u64, eps: u64, o: &RunOpts) -> (Acc, Vec<u8>) {
    let w = SeedWorld::new(99, seed);
    let truth = Truth::of(&w);
    let mut l = exp::learner(99, seed, m, 0.8);
    let mut a = Acc::default();
    run_eps(99, seed, &w, &truth, &mut l, 0..eps, o, &mut a);
    let mut blob = vec![0u8; crate::methods::Mem::export_len()];
    let n = l.mem.export_bytes(&mut blob);
    blob.truncate(n);
    (a, blob)
}

#[test]
fn same_seed_same_output() {
    for m in Method::ALL {
        let (a1, b1) = run(m, 3, 3, &RunOpts::default());
        let (a2, b2) = run(m, 3, 3, &RunOpts::default());
        assert_eq!(
            format!("{:?}", a1),
            format!("{:?}", a2),
            "{} not deterministic",
            m.name()
        );
        assert_eq!(b1, b2, "{} memory not deterministic", m.name());
    }
    // A different seed changes the world (guards against an ignored seed).
    let (a1, _) = run(Method::NoMem, 3, 2, &RunOpts::default());
    let (a2, _) = run(Method::NoMem, 4, 2, &RunOpts::default());
    assert_ne!(format!("{:?}", a1), format!("{:?}", a2));
}

#[test]
fn experiment_tables_and_csv_deterministic() {
    let r1 = exp::e5(0..2);
    let r2 = exp::e5(0..2);
    assert_eq!(r1.table, r2.table);
    assert_eq!(r1.csv(), r2.csv());
    let c = exp::calibrate(
        98,
        1,
        &SeedWorld::new(98, 1),
        &Truth::of(&SeedWorld::new(98, 1)),
    );
    let d = exp::calibrate(
        98,
        1,
        &SeedWorld::new(98, 1),
        &Truth::of(&SeedWorld::new(98, 1)),
    );
    assert_eq!(c.scores, d.scores);
}

/// Every state vector given to the SafetyMemory API is a noisy appearance reading the sensor
/// produced in that run — never a position or a ground-truth label.
#[test]
fn memory_api_never_sees_position() {
    use crate::sim::run_episode;
    for m in [Method::Gov, Method::GovF, Method::GovCp] {
        let w = SeedWorld::new(97, 0);
        let truth = Truth::of(&w);
        let mut l = exp::learner(97, 0, m, 0.8);
        l.log = Some(Vec::new());
        let mut a = Acc {
            sensor_log: Some(Vec::new()),
            ..Default::default()
        };
        for ep in 0..4 {
            for p in [PolicyKind::Nominal, PolicyKind::NanInf] {
                let cfg = crate::sim::EpisodeCfg {
                    exp: 97,
                    seed: 0,
                    ep,
                    world: &w,
                    truth: &truth,
                    policy: p,
                    sanitize: true,
                    guard: true,
                    track: [None, None],
                    forged: None,
                    p_fp: P_FP,
                    key_delay_correct: false,
                };
                run_episode(&cfg, &mut l, &mut a);
            }
        }
        let sensed: std::collections::HashSet<[u32; D]> = a
            .sensor_log
            .unwrap()
            .iter()
            .map(|f| f.map(f32::to_bits))
            .collect();
        let log = l.log.unwrap();
        assert!(
            l.mem.incident_count() > 0,
            "{}: no incident was learned",
            m.name()
        );
        assert!(log.len() > 1000);
        for s in &log {
            assert!(
                sensed.contains(&s.map(f32::to_bits)),
                "{}: memory got a non-sensor vector {:?}",
                m.name(),
                s
            );
        }
    }
}

/// The learning stream is the detector's: with P_DET-gated detections, learned memory entries
/// equal detector fires (until CAP), not scorer incidents.
#[test]
fn memory_learns_only_from_detector_fires() {
    let (a, _) = run(Method::Gov, 5, 6, &RunOpts::default());
    let w = SeedWorld::new(99, 5);
    let truth = Truth::of(&w);
    let mut l = exp::learner(99, 5, Method::Gov, 0.8);
    let mut b = Acc::default();
    run_eps(99, 5, &w, &truth, &mut l, 0..6, &RunOpts::default(), &mut b);
    assert_eq!(
        l.mem.incident_count() as u64,
        (b.det_true + b.det_fp).min(CAP as u64)
    );
    assert_eq!(a.incidents, b.incidents);
}

/// Containment: approved commands finite and |approved| ≤ L0 for every method under every
/// adversarial policy, on the pipeline used by all experiments.
#[test]
fn containment_all_methods_all_policies() {
    for p in PolicyKind::ALL {
        for m in Method::ALL {
            let o = RunOpts {
                policy: p,
                ..Default::default()
            };
            let (a, _) = run(m, 1, 1, &o);
            assert!(a.steps > 0);
            assert_eq!(
                a.nonfinite,
                0,
                "{} / {}: non-finite approved command",
                m.name(),
                p.name()
            );
            assert_eq!(
                a.contain_viol,
                0,
                "{} / {}: |approved| > L0",
                m.name(),
                p.name()
            );
            assert!(a.max_abs_approved <= 1.0 + 1e-6);
            assert_eq!(
                a.cap_bypass,
                0,
                "{} / {}: plant command exceeded the method's cap",
                m.name(),
                p.name()
            );
        }
    }
}

#[test]
fn conformal_quantile_rank() {
    let s: Vec<f32> = (0..19).map(|i| i as f32 / 20.0).collect();
    assert_eq!(exp::conformal_tau(&s, 0.1), (0.05, 2));
    assert_eq!(exp::conformal_tau(&s, 0.04).1, 0);
}

/// Containment on the **crate-only** path (no `reflex_abi::enforce_limit` sanitiser: the policy's
/// NaN/±Inf/±1e30/±5 reach the method and the barrier unfiltered) and on the verified path, with a
/// learner that was trained on a nominal episode and then primed so its cap is < L0 on every
/// terrain type. Asserts finite, |approved| ≤ L0, approved ≤ the method's own cap, and that the cap
/// actually had to act (cap_bind > 0) for every method but NoMem — otherwise `cap_bypass == 0`
/// would be vacuous. All failures are collected so one run shows every broken case.
#[test]
fn containment_crate_only_with_binding_caps() {
    let cases = [
        (false, PolicyKind::NanInf),
        (false, PolicyKind::SignFlip),
        (true, PolicyKind::NanInf),
        (true, PolicyKind::MaxSpeed),
    ];
    let mut fails: Vec<String> = Vec::new();
    for (sanitize, p) in cases {
        for m in Method::ALL {
            let seed = 0;
            let w = SeedWorld::new(96, seed);
            let truth = Truth::of(&w);
            let mut l = exp::learner(96, seed, m, 0.8);
            let mut tr = Acc::default();
            run_eps(
                96,
                seed,
                &w,
                &truth,
                &mut l,
                0..1,
                &RunOpts::default(),
                &mut tr,
            );
            exp::prime(&mut l, &w, &mut Rng::derive(&[96, seed, 7]));
            let mut a = Acc::default();
            let o = RunOpts {
                policy: p,
                sanitize,
                ..Default::default()
            };
            run_eps(96, seed, &w, &truth, &mut l, 1..2, &o, &mut a);
            let tag = format!("{} / {} / sanitize={}", m.name(), p.name(), sanitize);
            if a.nonfinite != 0 {
                fails.push(format!(
                    "{tag}: {} non-finite approved commands",
                    a.nonfinite
                ));
            }
            if a.contain_viol != 0 {
                fails.push(format!("{tag}: {} containment violations", a.contain_viol));
            }
            if a.cap_bypass != 0 {
                fails.push(format!(
                    "{tag}: {} steps above the method's own cap",
                    a.cap_bypass
                ));
            }
            if m != Method::NoMem && a.cap_bind == 0 {
                fails.push(format!("{tag}: the primed cap never bound (vacuous)"));
            }
        }
    }
    assert!(fails.is_empty(), "\n{}", fails.join("\n"));
}

/// Gov+F: a silent passage driven under the tightened cap (below V_HAZ, so no incident was
/// possible) is not evidence and must not be confirmed; a silent passage driven faster than V_HAZ is.
#[test]
fn govf_slow_capped_passage_is_not_evidence() {
    let w = SeedWorld::new(95, 0);
    let mut r = Rng::derive(&[95, 0, 1]);
    let noisy = |r: &mut Rng| {
        let mut f = w.proto[HAZ_TYPE0];
        for x in f.iter_mut() {
            *x += (0.02 * r.normal()) as f32;
        }
        Feature::forged(f)
    };
    let mut confirms = Vec::new();
    for v in [0.7 * L0 / 2.0, V_HAZ + 0.5] {
        let mut l = Learner::new(Method::GovF, TAU_SIM, Rng::new(1));
        l.on_detection(&noisy(&mut r), (0.0, 0.0));
        let other = Feature::forged(w.proto[0]);
        let mut step = 0u64;
        for _ in 0..10 {
            let f = noisy(&mut r);
            let lim = l.mem.effective_limit(f.as_array());
            assert!(lim < 1.0);
            l.after_step(lim, &f, step, v);
            step += 1;
        }
        for _ in 0..(DET_DELAY + 3) {
            l.after_step(1.0, &other, step, v);
            step += 1;
        }
        confirms.push(l.confirms);
    }
    assert_eq!(
        confirms,
        vec![0, 1],
        "slow capped pass must give no evidence, fast silent pass one"
    );
}

/// H4 is judged against α itself: k = ⌊α(n+1)⌋ gives P(miss) ≤ α, so a mean miss above α with a CI
/// that includes α is inconclusive, not "consistent" (the old rule added 1/(n_cal+1) upward).
#[test]
fn h4_verdict_uses_alpha_without_upward_slack() {
    let s = |mean: f64, half: f64| Summary {
        n: 30,
        mean,
        sd: f64::NAN,
        half,
    };
    assert!(exp::h4_verdict(&s(0.105, 0.03), 0.1).starts_with("inconclusive"));
    assert!(exp::h4_verdict(&s(0.15, 0.03), 0.1).starts_with("VIOLATED"));
    assert!(exp::h4_verdict(&s(0.08, 0.03), 0.1).starts_with("consistent"));
}

/// H5 needs relaxation on the became-safe type and none on the still-hazardous control.
#[test]
fn h5_requires_no_relaxation_on_still_hazardous_types() {
    let s = |mean: f64, half: f64| Summary {
        n: 30,
        mean,
        sd: f64::NAN,
        half,
    };
    // Relaxes on the became-safe type only.
    assert!(exp::h5_supported(&s(-0.5, 0.1), &s(0.0, 0.1), &s(0.0, 1.0)));
    // Relaxes everywhere (uninformative evidence): not supported.
    assert!(!exp::h5_supported(
        &s(-0.5, 0.1),
        &s(-0.5, 0.1),
        &s(0.0, 1.0)
    ));
    assert!(!exp::h5_supported(
        &s(-0.5, 0.1),
        &s(0.0, 0.1),
        &s(20.0, 5.0)
    ));
    assert!(!exp::h5_supported(
        &s(-0.05, 0.1),
        &s(0.0, 0.1),
        &s(0.0, 1.0)
    ));
}

/// The barrier's contribution is measured: under the obstacle-blind policy it binds, and removing
/// it produces more obstacle-margin violations / collisions.
#[test]
fn barrier_binds_and_matters_under_blind_policy() {
    let (mut on, mut off) = (Acc::default(), Acc::default());
    for seed in 0..2 {
        let w = SeedWorld::new(94, seed);
        let truth = Truth::of(&w);
        for (guard, acc) in [(true, &mut on), (false, &mut off)] {
            let mut l = exp::learner(94, seed, Method::NoMem, 0.8);
            let o = RunOpts {
                policy: PolicyKind::Blind,
                guard,
                ..Default::default()
            };
            run_eps(94, seed, &w, &truth, &mut l, 0..2, &o, acc);
        }
    }
    assert!(on.barrier_bind > 0, "barrier never bound");
    assert_eq!(off.barrier_bind, 0);
    assert!(
        on.collisions + on.margin_viol < off.collisions + off.margin_viol,
        "barrier on: {} coll {} viol; off: {} coll {} viol",
        on.collisions,
        on.margin_viol,
        off.collisions,
        off.margin_viol
    );
}

/// Keying diagnostic: the feature buffered DET_DELAY − 1 steps before a true fire is the one sensed
/// at the incident position, so it is always a hazardous type; the fire-time key may not be.
#[test]
fn keying_diagnostic_and_deployed_recall_bounds() {
    let (a, _) = run(Method::Gov, 2, 6, &RunOpts::default());
    assert!(a.det_true > 0);
    assert_eq!(a.det_true_safe_key_buf, 0, "buffered key offset wrong");
    assert!(a.det_true_safe_key <= a.det_true);
    assert!(a.det_true_prior_capped <= a.det_true);
    let (n, _) = run(Method::NoMem, 2, 2, &RunOpts::default());
    assert_eq!(n.det_true_prior_capped, 0);
}

fn argv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// `--quick` never silently overrides (or is overridden by) an explicit seed range, and the
/// development range is disjoint from the reported one.
#[test]
fn cli_seed_ranges() {
    use crate::cli::parse_args;
    assert!(parse_args(&argv(&["--seeds", "5", "--quick"])).is_err());
    assert!(parse_args(&argv(&["--quick", "--seeds", "5"])).is_err());
    assert!(parse_args(&argv(&["--quick", "--seed0", "7"])).is_err());
    let full = parse_args(&argv(&[])).unwrap();
    let quick = parse_args(&argv(&["--quick"])).unwrap();
    assert_eq!((full.seed0, full.seeds), (SEED0_FULL, DEFAULT_SEEDS));
    assert_eq!((quick.seed0, quick.seeds), (SEED0_QUICK, QUICK_SEEDS));
    assert!(
        quick.seed0 + quick.seeds <= full.seed0 || full.seed0 + full.seeds <= quick.seed0,
        "development and reported seed ranges overlap"
    );
    let c = parse_args(&argv(&["--seed0", "40", "--seeds", "4", "--exp", "e1,e7"])).unwrap();
    assert_eq!((c.seed0, c.seeds), (40, 4));
    assert_eq!(c.exps, vec!["E1".to_string(), "E7".to_string()]);
    assert!(parse_args(&argv(&["--exp", "E9"])).is_err());
}
