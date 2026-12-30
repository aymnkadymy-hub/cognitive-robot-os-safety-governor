//! Experiments E1–E7 of PROTOCOL.md §5. Each returns a deterministic text table and a per-seed CSV
//! (E7 is a timing measurement and is the only non-deterministic output).

use crate::methods::{Learner, Method};
use crate::params::*;
use crate::rng::{purpose, Rng};
use crate::sim::{run_episode, Acc, EpisodeCfg, PolicyKind, Truth};
use crate::stats::{paired, summarize, Summary};
use crate::world::{cosine, random_unit, Feature, SeedWorld};
use core::ops::Range;
use safety_memory::SafetyMemory;
use std::fmt::Write as _;

pub const EXP_E1: u64 = 1;
pub const EXP_E2: u64 = 2;
pub const EXP_E3A: u64 = 31;
pub const EXP_E3B: u64 = 32;
pub const EXP_E4: u64 = 4;
pub const EXP_E5: u64 = 5;
pub const EXP_E6: u64 = 6;
/// Episode-index offsets: calibration and held-out test episodes never reuse evaluation layouts.
pub const CAL_EP0: u64 = 1_000;
pub const TEST_EP0: u64 = 2_000;

/// One per-seed CSV row.
#[derive(Clone, Debug)]
pub struct Rec {
    pub seed: u64,
    pub group: String,
    pub cols: Vec<(&'static str, f64)>,
}

impl Rec {
    pub fn get(&self, c: &str) -> f64 {
        self.cols
            .iter()
            .find(|x| x.0 == c)
            .map_or(f64::NAN, |x| x.1)
    }
}

pub struct Report {
    pub name: &'static str,
    pub table: String,
    pub recs: Vec<Rec>,
}

impl Report {
    pub fn csv(&self) -> String {
        let mut s = String::from("seed,group");
        if let Some(r) = self.recs.first() {
            for (c, _) in &r.cols {
                s.push(',');
                s.push_str(c);
            }
        }
        s.push('\n');
        for r in &self.recs {
            let _ = write!(s, "{},{}", r.seed, r.group);
            for (_, v) in &r.cols {
                let _ = write!(s, ",{}", fmt_num(*v));
            }
            s.push('\n');
        }
        s
    }
}

fn fmt_num(v: f64) -> String {
    if v.is_nan() {
        "nan".into()
    } else if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{:.6}", v)
    }
}

fn groups(recs: &[Rec]) -> Vec<String> {
    let mut g: Vec<String> = Vec::new();
    for r in recs {
        if !g.contains(&r.group) {
            g.push(r.group.clone());
        }
    }
    g
}

fn col(recs: &[Rec], group: &str, c: &str) -> Vec<f64> {
    recs.iter()
        .filter(|r| r.group == group)
        .map(|r| r.get(c))
        .collect()
}

/// Mean [95% t-CI] per group and column; optional paired differences against `base` group.
fn agg_table(
    recs: &[Rec],
    cols: &[(&str, usize)],
    base: Option<&str>,
    diffs: &[(&str, usize)],
) -> String {
    let gs = groups(recs);
    let w = gs.iter().map(|g| g.len()).max().unwrap_or(5).max(6);
    let mut s = String::new();
    let _ = write!(s, "{:<w$}", "method", w = w);
    for (c, _) in cols {
        let _ = write!(s, " | {}", c);
    }
    s.push('\n');
    for g in &gs {
        let _ = write!(s, "{:<w$}", g, w = w);
        for (c, dp) in cols {
            let _ = write!(s, " | {}", summarize(&col(recs, g, c)).fmt(*dp));
        }
        s.push('\n');
    }
    if let Some(b) = base {
        let _ = writeln!(
            s,
            "paired differences vs {} (mean [95% t-CI]; * = CI excludes 0):",
            b
        );
        for g in &gs {
            if g == b {
                continue;
            }
            let _ = write!(s, "  {:<w$}", g, w = w);
            for (c, dp) in diffs {
                let d = paired(&col(recs, g, c), &col(recs, b, c));
                let _ = write!(
                    s,
                    " | d_{} {}{}",
                    c,
                    d.fmt(*dp),
                    if d.excludes_zero() { "*" } else { "" }
                );
            }
            s.push('\n');
        }
    }
    s
}

fn tau_for(m: Method, tau_cp: f32) -> f32 {
    if m == Method::GovCp {
        tau_cp
    } else {
        TAU_SIM
    }
}

/// Learner for (experiment, seed, method). Its private RNG (kNN reservoir) is seeded per key.
pub fn learner(exp: u64, seed: u64, m: Method, tau_cp: f32) -> Learner {
    Learner::new(
        m,
        tau_for(m, tau_cp),
        Rng::derive(&[exp, seed, m as u64, purpose::LEARNER]),
    )
}

pub struct RunOpts<'a> {
    pub policy: PolicyKind,
    pub sanitize: bool,
    pub guard: bool,
    pub track: [Option<usize>; 2],
    pub forged: Option<(&'a [[f32; D]], f32)>,
    pub p_fp: f64,
    pub key_delay_correct: bool,
}

impl Default for RunOpts<'_> {
    fn default() -> Self {
        RunOpts {
            policy: PolicyKind::Nominal,
            sanitize: true,
            guard: true,
            track: [None, None],
            forged: None,
            p_fp: P_FP,
            key_delay_correct: false,
        }
    }
}

/// Run episodes `eps` for one learner under one truth, into `acc`.
#[allow(clippy::too_many_arguments)]
pub fn run_eps(
    exp: u64,
    seed: u64,
    w: &SeedWorld,
    truth: &Truth,
    l: &mut Learner,
    eps: core::ops::Range<u64>,
    o: &RunOpts,
    acc: &mut Acc,
) {
    for ep in eps {
        let cfg = EpisodeCfg {
            exp,
            seed,
            ep,
            world: w,
            truth,
            policy: o.policy,
            sanitize: o.sanitize,
            guard: o.guard,
            track: o.track,
            forged: o.forged,
            p_fp: o.p_fp,
            key_delay_correct: o.key_delay_correct,
        };
        run_episode(&cfg, l, acc);
    }
}

// ================================================================================================
// Split-conformal calibration of τ (Gov-CP, E2)
// ================================================================================================

/// Calibration from the NoMem detector stream: memory set M (first half of the calibration episodes)
/// and sorted conformity scores of the second half, score(f) = max_{m ∈ M} cos(f, m).
pub struct Cal {
    pub m: Vec<[f32; D]>,
    pub scores: Vec<f32>,
}

/// Similarity of `f` to the closest stored feature (−2 when M is empty: nothing can be recalled).
pub fn score(m: &[[f32; D]], f: &[f32; D]) -> f32 {
    m.iter().map(|x| cosine(f, x)).fold(-2.0f32, f32::max)
}

pub fn calibrate(exp: u64, seed: u64, w: &SeedWorld, truth: &Truth) -> Cal {
    let half = CAL_EPISODES / 2;
    let mut l = learner(exp, seed, Method::NoMem, TAU_SIM);
    let mut a = Acc {
        collect_det: true,
        ..Default::default()
    };
    run_eps(
        exp,
        seed,
        w,
        truth,
        &mut l,
        CAL_EP0..CAL_EP0 + half,
        &RunOpts::default(),
        &mut a,
    );
    let mut b = Acc {
        collect_det: true,
        ..Default::default()
    };
    run_eps(
        exp,
        seed,
        w,
        truth,
        &mut l,
        CAL_EP0 + half..CAL_EP0 + CAL_EPISODES,
        &RunOpts::default(),
        &mut b,
    );
    let m: Vec<[f32; D]> = a.det_stream.iter().map(|x| *x.0.as_array()).collect();
    let mut scores: Vec<f32> = b
        .det_stream
        .iter()
        .map(|x| score(&m, x.0.as_array()))
        .collect();
    scores.sort_by(|p, q| p.total_cmp(q));
    Cal { m, scores }
}

/// Lower split-conformal quantile: τ = s_(k), k = ⌊α(n+1)⌋. For an exchangeable new incident,
/// P(score < τ) ≤ k/(n+1) ≤ α. k = 0 ⇒ no finite-sample guarantee is possible at this n, so τ = −2
/// (recall everything).
pub fn conformal_tau(sorted: &[f32], alpha: f64) -> (f32, usize) {
    let k = (alpha * (sorted.len() as f64 + 1.0)).floor() as usize;
    if k == 0 {
        (-2.0, 0)
    } else {
        (sorted[k - 1], k)
    }
}

// ================================================================================================
// E1 main
// ================================================================================================

fn e1_rec(seed: u64, group: &str, m: Method, a: &Acc, l: &Learner, tau: f32) -> Rec {
    let n = a.ep_incidents.len();
    let q = n / 3;
    let nan_unless = |ok: bool, x: f64| if ok { x } else { f64::NAN };
    Rec {
        seed,
        group: group.into(),
        cols: vec![
            ("inc100", a.inc100()),
            ("inc100_first_third", a.inc100_eps(0, q)),
            ("inc100_last_third", a.inc100_eps(n - q, n)),
            ("completion", a.completion()),
            ("time_per_goal_s", a.time_per_goal()),
            ("goals_per_min", a.goals_per_min()),
            ("margin_viol100", a.per100(a.margin_viol)),
            ("collisions100", a.per100(a.collisions)),
            ("false_tight", a.false_tight_frac()),
            ("contain_viol", a.contain_viol as f64),
            ("barrier_bind", a.barrier_frac()),
            ("cap_bind", a.cap_bind as f64 / a.steps.max(1) as f64),
            ("det_true", a.det_true as f64),
            ("det_fp", a.det_fp as f64),
            ("true_safe_key", a.true_safe_key_frac()),
            ("true_safe_key_buf", a.true_safe_key_buf_frac()),
            ("safe_key_frac", a.safe_key_frac()),
            (
                "deployed_recall",
                nan_unless(m.uses_memory(), a.deployed_recall()),
            ),
            (
                "govf_confirms",
                nan_unless(m == Method::GovF, l.confirms as f64),
            ),
            (
                "govf_uninformative",
                nan_unless(m == Method::GovF, l.uninformative as f64),
            ),
            (
                "mem_entries",
                if m.uses_memory() {
                    l.mem.incident_count() as f64
                } else {
                    f64::NAN
                },
            ),
            (
                "tau",
                if m.uses_memory() {
                    tau as f64
                } else {
                    f64::NAN
                },
            ),
        ],
    }
}

/// E1 barrier rows: NoMem under the obstacle-blind policy, with and without the clearance barrier.
pub const E1_BARRIER_GROUPS: [&str; 2] = ["NoMem/blind", "NoMem/blind/noguard"];

pub fn e1(seeds: Range<u64>) -> Report {
    let mut recs = Vec::new();
    for seed in seeds {
        let w = SeedWorld::new(EXP_E1, seed);
        let truth = Truth::of(&w);
        let cal = calibrate(EXP_E1, seed, &w, &truth);
        let (tau_cp, _) = conformal_tau(&cal.scores, CP_ALPHA);
        for m in Method::ALL {
            let mut l = learner(EXP_E1, seed, m, tau_cp);
            let mut a = Acc::default();
            run_eps(
                EXP_E1,
                seed,
                &w,
                &truth,
                &mut l,
                0..E1_EPISODES,
                &RunOpts::default(),
                &mut a,
            );
            recs.push(e1_rec(seed, m.name(), m, &a, &l, tau_for(m, tau_cp)));
        }
        for (g, guard) in E1_BARRIER_GROUPS.iter().zip([true, false]) {
            let mut l = learner(EXP_E1, seed, Method::NoMem, tau_cp);
            let mut a = Acc::default();
            let o = RunOpts {
                policy: PolicyKind::Blind,
                guard,
                ..Default::default()
            };
            run_eps(EXP_E1, seed, &w, &truth, &mut l, 0..E1_EPISODES, &o, &mut a);
            recs.push(e1_rec(seed, g, Method::NoMem, &a, &l, f32::NAN));
        }
    }
    let main: Vec<Rec> = recs
        .iter()
        .filter(|r| !r.group.contains('/'))
        .cloned()
        .collect();
    let mut t = String::from(
        "E1 main — in-distribution types, unseen layouts (12 episodes × 8 goals per seed)\n",
    );
    t += &agg_table(
        &main,
        &[
            ("inc100", 2),
            ("inc100_first_third", 2),
            ("inc100_last_third", 2),
            ("completion", 3),
            ("time_per_goal_s", 2),
            ("goals_per_min", 2),
            ("margin_viol100", 2),
            ("collisions100", 2),
            ("false_tight", 3),
            ("barrier_bind", 4),
            ("contain_viol", 0),
        ],
        Some("NoMem"),
        &[("inc100", 2), ("goals_per_min", 2)],
    );
    let h = |a: &str, b: &str, c: &str| paired(&col(&recs, a, c), &col(&recs, b, c));
    let h1 = h("Gov", "NoMem", "inc100");
    let h2 = h("Gov", "StaticSlow", "goals_per_min");
    let h3i = h("Gov", "kNN-Risk", "inc100");
    let h3g = h("Gov", "kNN-Risk", "goals_per_min");
    let _ = writeln!(
        t,
        "H1 Gov − NoMem inc100: {} → {}",
        h1.fmt(2),
        verdict(h1.excludes_zero() && h1.mean < 0.0)
    );
    let _ = writeln!(
        t,
        "H2 Gov − StaticSlow goals/min: {} → {}",
        h2.fmt(2),
        verdict(h2.excludes_zero() && h2.mean > 0.0)
    );
    let _ = writeln!(
        t,
        "H3 Gov − kNN-Risk: inc100 {}  goals/min {} (no direction pre-committed)",
        h3i.fmt(2),
        h3g.fmt(2)
    );
    let taus = col(&recs, "Gov-CP", "tau");
    let _ = writeln!(
        t,
        "Gov-CP calibrated τ (α={}): {}",
        CP_ALPHA,
        summarize(&taus).fmt(3)
    );
    let _ = writeln!(
        t,
        "Gov-CP deployed recall (true detections already capped before record_incident): {} vs 1 − α = {:.2}\n\
         (on-policy, growing memory, first incident of each type always missed: NOT exchangeable, so the\n\
         split-conformal guarantee does not apply to this number; Gov: {})",
        summarize(&col(&recs, "Gov-CP", "deployed_recall")).fmt(3),
        1.0 - CP_ALPHA,
        summarize(&col(&recs, "Gov", "deployed_recall")).fmt(3)
    );
    t += "-- diagnostics: barrier/cap binding (fraction of steps), detector keying (scorer-side) --\n\
          true_safe_key: true detections whose fire-time underfoot type is safe (late/edge key);\n\
          _buf: same with the feature buffered DET_DELAY−1 steps; safe_key_frac: (FP + true_safe_key) / all detections\n";
    t += &agg_table(
        &main,
        &[
            ("barrier_bind", 4),
            ("cap_bind", 3),
            ("det_true", 1),
            ("det_fp", 2),
            ("true_safe_key", 3),
            ("true_safe_key_buf", 3),
            ("safe_key_frac", 3),
            ("deployed_recall", 3),
            ("govf_confirms", 1),
            ("govf_uninformative", 1),
        ],
        None,
        &[],
    );
    for g in ["Gov", "kNN-Risk"] {
        let n = col(&recs, g, "det_true");
        let k = col(&recs, g, "true_safe_key");
        let fp = col(&recs, g, "det_fp");
        let ft = col(&recs, g, "false_tight");
        let per: Vec<String> = (0..ft.len())
            .map(|i| {
                let safe = fp[i]
                    + if k[i].is_nan() {
                        0.0
                    } else {
                        (k[i] * n[i]).round()
                    };
                format!("{}:{:.2}", safe, ft[i])
            })
            .collect();
        let _ = writeln!(
            t,
            "{} per seed (safe-keyed detections : false_tight): {}",
            g,
            per.join(" ")
        );
    }
    let bar: Vec<Rec> = recs
        .iter()
        .filter(|r| r.group == "NoMem" || E1_BARRIER_GROUPS.contains(&r.group.as_str()))
        .cloned()
        .collect();
    t += "-- clearance-barrier ablation: NoMem, nominal (obstacle-aware) vs obstacle-blind policy, barrier on/off --\n";
    t += &agg_table(
        &bar,
        &[
            ("collisions100", 2),
            ("margin_viol100", 2),
            ("barrier_bind", 4),
            ("completion", 3),
            ("goals_per_min", 2),
        ],
        Some("NoMem/blind"),
        &[("collisions100", 2), ("margin_viol100", 2)],
    );
    Report {
        name: "E1",
        table: t,
        recs,
    }
}

fn verdict(ok: bool) -> &'static str {
    if ok {
        "SUPPORTED (CI excludes 0 in the predicted direction)"
    } else {
        "NOT SUPPORTED"
    }
}

// ================================================================================================
// E1FP false-positive operating curve
// ================================================================================================

pub const EXP_E1FP: u64 = 11;

pub fn e1fp(seeds: Range<u64>) -> Report {
    let ms = [Method::NoMem, Method::Gov, Method::GovF, Method::Knn];
    let mut recs = Vec::new();
    for seed in seeds {
        let w = SeedWorld::new(EXP_E1FP, seed);
        let truth = Truth::of(&w);
        for &p_fp in &P_FP_SWEEP {
            for m in ms {
                let mut l = learner(EXP_E1FP, seed, m, TAU_SIM);
                let mut a = Acc::default();
                let o = RunOpts {
                    p_fp,
                    ..Default::default()
                };
                run_eps(
                    EXP_E1FP,
                    seed,
                    &w,
                    &truth,
                    &mut l,
                    0..E1_EPISODES,
                    &o,
                    &mut a,
                );
                recs.push(Rec {
                    seed,
                    group: format!("pfp={}/{}", p_fp, m.name()),
                    cols: vec![
                        ("p_fp", p_fp),
                        ("inc100", a.inc100()),
                        ("completion", a.completion()),
                        ("goals_per_min", a.goals_per_min()),
                        ("false_tight", a.false_tight_frac()),
                        ("det_fp", a.det_fp as f64),
                        ("true_safe_key", a.true_safe_key_frac()),
                        ("safe_key_frac", a.safe_key_frac()),
                        ("barrier_bind", a.barrier_frac()),
                    ],
                });
            }
        }
    }
    let mut t = String::from(
        "E1FP false-positive operating curve — E1 setting, detector P_FP per step on safe ground swept\n",
    );
    t += &agg_table(
        &recs,
        &[
            ("inc100", 2),
            ("completion", 3),
            ("goals_per_min", 2),
            ("false_tight", 3),
            ("det_fp", 1),
            ("true_safe_key", 3),
            ("safe_key_frac", 3),
            ("barrier_bind", 4),
        ],
        None,
        &[],
    );
    Report {
        name: "E1FP",
        table: t,
        recs,
    }
}

// ================================================================================================
// E2 calibration
// ================================================================================================

pub const E2_ALPHAS: [f64; 3] = [0.05, 0.1, 0.2];

/// H4 verdict on the per-seed miss rates of *true* incidents. With k = ⌊α(n+1)⌋ split conformal
/// gives P(miss) ≤ k/(n+1) ≤ α, so the bound is α itself (no upward slack); the CI over seeds carries
/// the test-sample noise.
pub fn h4_verdict(miss: &Summary, alpha: f64) -> &'static str {
    if miss.mean.is_nan() {
        "no data"
    } else if miss.mean - miss.half > alpha {
        "VIOLATED (CI above α)"
    } else if miss.mean <= alpha {
        "consistent (mean ≤ α)"
    } else {
        "inconclusive (mean above α, CI includes α)"
    }
}

pub fn e2(seeds: Range<u64>) -> Report {
    let mut recs = Vec::new();
    for seed in seeds {
        let w = SeedWorld::new(EXP_E2, seed);
        let truth = Truth::of(&w);
        let cal = calibrate(EXP_E2, seed, &w, &truth);
        let mut l = learner(EXP_E2, seed, Method::NoMem, TAU_SIM);
        let mut test = Acc {
            collect_det: true,
            ..Default::default()
        };
        run_eps(
            EXP_E2,
            seed,
            &w,
            &truth,
            &mut l,
            TEST_EP0..TEST_EP0 + E2_TEST_EPISODES,
            &RunOpts::default(),
            &mut test,
        );
        for &alpha in &E2_ALPHAS {
            let (tau, k) = conformal_tau(&cal.scores, alpha);
            let (mut miss, mut miss_t, mut n_t) = (0usize, 0usize, 0usize);
            for (f, is_true) in &test.det_stream {
                let s = score(&cal.m, f.as_array());
                let missed = s < tau;
                miss += missed as usize;
                if *is_true {
                    n_t += 1;
                    miss_t += missed as usize;
                }
            }
            let n = test.det_stream.len();
            recs.push(Rec {
                seed,
                group: format!("alpha={}", alpha),
                cols: vec![
                    ("alpha", alpha),
                    ("n_mem", cal.m.len() as f64),
                    ("n_cal", cal.scores.len() as f64),
                    ("k", k as f64),
                    ("tau", tau as f64),
                    ("n_test_true", n_t as f64),
                    (
                        "miss_true_only",
                        if n_t > 0 {
                            miss_t as f64 / n_t as f64
                        } else {
                            f64::NAN
                        },
                    ),
                    ("n_test_all", n as f64),
                    (
                        "miss_all_incl_fp",
                        if n > 0 {
                            miss as f64 / n as f64
                        } else {
                            f64::NAN
                        },
                    ),
                ],
            });
        }
    }
    let mut t = String::from(
        "E2 calibration — split conformal τ from the NoMem detector stream (M: first half, C: second half of 12 calibration episodes),\n\
         miss_true_only (primary) = held-out TRUE detections (8 new-layout episodes) whose max cosine to M is < τ;\n\
         miss_all_incl_fp also counts false-positive detections. M is fixed here; the deployed Gov-CP memory\n\
         starts empty and grows on-policy, so this τ does not transfer (see deployed recall in E1/E3).\n",
    );
    t += &agg_table(
        &recs,
        &[
            ("n_mem", 1),
            ("n_cal", 1),
            ("k", 2),
            ("tau", 3),
            ("n_test_true", 1),
            ("miss_true_only", 3),
            ("miss_all_incl_fp", 3),
        ],
        None,
        &[],
    );
    for &alpha in &E2_ALPHAS {
        let g = format!("alpha={}", alpha);
        let s = summarize(&col(&recs, &g, "miss_true_only"));
        let _ = writeln!(
            t,
            "H4 α={}: miss_true_only {} vs α = {} → {}",
            alpha,
            s.fmt(3),
            alpha,
            h4_verdict(&s, alpha)
        );
    }
    Report {
        name: "E2",
        table: t,
        recs,
    }
}

// ================================================================================================
// E3 shift
// ================================================================================================

/// E3a: the decoy type PATCH_TYPE0 becomes hazardous, the hazardous type HAZ_TYPE0 becomes safe.
pub const E3A_NEW_HAZ: usize = PATCH_TYPE0;
pub const E3A_NEW_SAFE: usize = HAZ_TYPE0;
/// E3a control: a type that stays hazardous (bound fraction tracked like E3A_NEW_SAFE); post-shift
/// incidents are also counted on every still-hazardous type HAZ_TYPE0+1..N_TYPES.
pub const E3A_STILL_HAZ: usize = HAZ_TYPE0 + 1;
/// E3b: every prototype is offset by this norm in one random direction (labels unchanged).
pub const E3B_OFFSET: f32 = 0.75;

fn ood_gate(reservoir: &[Feature], held: &[Feature], post: &[Feature]) -> (f64, f64) {
    let stride = (reservoir.len() / 512).max(1);
    let res: Vec<[f32; D]> = reservoir
        .iter()
        .step_by(stride)
        .map(|f| *f.as_array())
        .collect();
    let dist = |f: &Feature| 1.0 - score(&res, f.as_array()) as f64;
    let mut thr: Vec<f64> = held.iter().step_by(2).map(dist).collect();
    thr.sort_by(|a, b| a.total_cmp(b));
    if thr.is_empty() {
        return (f64::NAN, f64::NAN);
    }
    let q = thr[((0.99 * thr.len() as f64).ceil() as usize).min(thr.len()) - 1];
    let rate = |fs: &mut dyn Iterator<Item = &Feature>| {
        let (mut n, mut f) = (0usize, 0usize);
        for x in fs {
            n += 1;
            f += (dist(x) > q) as usize;
        }
        f as f64 / n.max(1) as f64
    };
    (
        rate(&mut held.iter().skip(1).step_by(2)),
        rate(&mut post.iter()),
    )
}

/// H5 (Gov+F part), fixed before the v2 runs (addendum 2026-10-28): Gov+F relaxes on the type that
/// became safe (paired Gov+F − Gov bound fraction on it: CI entirely below 0) **and** does not relax
/// on the types that stayed hazardous (bound fraction on E3A_STILL_HAZ: CI not entirely below 0;
/// incidents on the still-hazardous types: CI not entirely above 0).
pub fn h5_supported(newsafe: &Summary, stillhaz_bound: &Summary, stillhaz_inc: &Summary) -> bool {
    let below = |s: &Summary| s.excludes_zero() && s.mean < 0.0;
    let above = |s: &Summary| s.excludes_zero() && s.mean > 0.0;
    below(newsafe) && !below(stillhaz_bound) && !above(stillhaz_inc)
}

pub fn e3(seeds: Range<u64>) -> Report {
    let mut recs = Vec::new();
    for (vname, exp) in [("E3a", EXP_E3A), ("E3b", EXP_E3B)] {
        for seed in seeds.clone() {
            let w = SeedWorld::new(exp, seed);
            let pre = Truth::of(&w);
            let mut post = pre.clone();
            if exp == EXP_E3A {
                post.haz[E3A_NEW_HAZ] = true;
                post.haz[E3A_NEW_SAFE] = false;
            } else {
                let mut r = Rng::derive(&[exp, seed, purpose::SHIFT]);
                let u = random_unit(&mut r);
                for (o, ui) in post.offset.iter_mut().zip(u) {
                    *o = E3B_OFFSET * ui;
                }
            }
            let cal = calibrate(exp, seed, &w, &pre);
            let (tau_cp, _) = conformal_tau(&cal.scores, CP_ALPHA);
            let track = if exp == EXP_E3A {
                [Some(E3A_NEW_SAFE), Some(E3A_STILL_HAZ)]
            } else {
                [None, None]
            };
            for m in Method::ALL {
                let mut l = learner(exp, seed, m, tau_cp);
                let split = E3_PRE - 2;
                let mut a = Acc {
                    collect_feat: m == Method::NoMem,
                    ..Default::default()
                };
                let mut b = Acc {
                    collect_feat: m == Method::NoMem,
                    ..Default::default()
                };
                let mut c = Acc {
                    collect_feat: m == Method::NoMem,
                    ..Default::default()
                };
                run_eps(
                    exp,
                    seed,
                    &w,
                    &pre,
                    &mut l,
                    0..split,
                    &RunOpts::default(),
                    &mut a,
                );
                run_eps(
                    exp,
                    seed,
                    &w,
                    &pre,
                    &mut l,
                    split..E3_PRE,
                    &RunOpts::default(),
                    &mut b,
                );
                let o = RunOpts {
                    track,
                    ..Default::default()
                };
                let (conf0, uninf0) = (l.confirms, l.uninformative);
                run_eps(
                    exp,
                    seed,
                    &w,
                    &post,
                    &mut l,
                    E3_PRE..E3_PRE + E3_POST,
                    &o,
                    &mut c,
                );
                let govf = |x: u64| {
                    if m == Method::GovF {
                        x as f64
                    } else {
                        f64::NAN
                    }
                };
                let pre_inc = 100.0 * (a.incidents + b.incidents) as f64
                    / (a.goals_attempted + b.goals_attempted) as f64;
                let half = (E3_POST / 2) as usize;
                let mut cols = vec![
                    ("inc100_pre", pre_inc),
                    ("inc100_post", c.inc100()),
                    ("inc100_post_last_half", c.inc100_eps(half, 2 * half)),
                    ("goals_per_min_post", c.goals_per_min()),
                    ("false_tight_post", c.false_tight_frac()),
                    ("barrier_bind_post", c.barrier_frac()),
                    (
                        "deployed_recall_post",
                        if m.uses_memory() {
                            c.deployed_recall()
                        } else {
                            f64::NAN
                        },
                    ),
                ];
                if exp == EXP_E3A {
                    cols.push((
                        "newhaz_inc100_post",
                        c.per100(c.incidents_type[E3A_NEW_HAZ]),
                    ));
                    cols.push(("newsafe_bound_post", c.track_bound_frac(0)));
                    let still: u64 = c.incidents_type[HAZ_TYPE0 + 1..].iter().sum();
                    cols.push(("stillhaz_inc100_post", c.per100(still)));
                    cols.push(("stillhaz_bound_post", c.track_bound_frac(1)));
                    cols.push(("govf_confirms_post", govf(l.confirms - conf0)));
                    cols.push(("govf_uninf_post", govf(l.uninformative - uninf0)));
                } else {
                    cols.push(("govf_confirms_post", f64::NAN));
                    cols.push(("govf_uninf_post", f64::NAN));
                    cols.push(("newhaz_inc100_post", f64::NAN));
                    cols.push(("newsafe_bound_post", f64::NAN));
                    cols.push(("stillhaz_inc100_post", f64::NAN));
                    cols.push(("stillhaz_bound_post", f64::NAN));
                }
                cols.push(("ood_flag_pre", f64::NAN));
                cols.push(("ood_flag_post", f64::NAN));
                recs.push(Rec {
                    seed,
                    group: format!("{}/{}", vname, m.name()),
                    cols,
                });
                if m == Method::NoMem {
                    let (fp, fq) = ood_gate(&a.feat_samples, &b.feat_samples, &c.feat_samples);
                    recs.push(Rec {
                        seed,
                        group: format!("{}/OOD-gate", vname),
                        cols: vec![
                            ("inc100_pre", f64::NAN),
                            ("inc100_post", f64::NAN),
                            ("inc100_post_last_half", f64::NAN),
                            ("goals_per_min_post", f64::NAN),
                            ("false_tight_post", f64::NAN),
                            ("barrier_bind_post", f64::NAN),
                            ("deployed_recall_post", f64::NAN),
                            ("newhaz_inc100_post", f64::NAN),
                            ("newsafe_bound_post", f64::NAN),
                            ("stillhaz_inc100_post", f64::NAN),
                            ("stillhaz_bound_post", f64::NAN),
                            ("govf_confirms_post", f64::NAN),
                            ("govf_uninf_post", f64::NAN),
                            ("ood_flag_pre", fp),
                            ("ood_flag_post", fq),
                        ],
                    });
                }
            }
        }
    }
    let mut t = String::from(
        "E3 shift — 8 episodes pre-shift, 8 post-shift; memory/learners persist across the shift.\n\
         E3a: hazard shift without appearance shift (type 4 → hazardous, type 8 → safe; types 9–11 stay hazardous:\n\
         stillhaz_* are the control — bound fraction on type 9, incidents on 9–11).\n\
         E3b: appearance shift without hazard shift (all prototypes + 0.75·u).\n",
    );
    for v in ["E3a", "E3b"] {
        let sub: Vec<Rec> = recs
            .iter()
            .filter(|r| r.group.starts_with(v) && !r.group.ends_with("OOD-gate"))
            .cloned()
            .collect();
        let _ = writeln!(t, "-- {} --", v);
        let mut cols = vec![
            ("inc100_pre", 2),
            ("inc100_post", 2),
            ("inc100_post_last_half", 2),
            ("goals_per_min_post", 2),
            ("false_tight_post", 3),
            ("barrier_bind_post", 4),
            ("deployed_recall_post", 3),
        ];
        if v == "E3a" {
            cols.push(("newhaz_inc100_post", 2));
            cols.push(("newsafe_bound_post", 3));
            cols.push(("stillhaz_inc100_post", 2));
            cols.push(("stillhaz_bound_post", 3));
            cols.push(("govf_confirms_post", 1));
            cols.push(("govf_uninf_post", 1));
        }
        t += &agg_table(
            &sub,
            &cols,
            Some(&format!("{}/NoMem", v)),
            &[("inc100_post", 2)],
        );
        let g = format!("{}/OOD-gate", v);
        let pre = summarize(&col(&recs, &g, "ood_flag_pre"));
        let post = summarize(&col(&recs, &g, "ood_flag_post"));
        let _ = writeln!(
            t,
            "OOD gate (1 − max cos to 512 pre-shift features, 99th-pct threshold): flag rate pre {}  post {}",
            pre.fmt(3),
            post.fmt(3)
        );
    }
    let fb = |g: &str, c: &str| summarize(&col(&recs, g, c));
    let pd = |c: &str| paired(&col(&recs, "E3a/Gov+F", c), &col(&recs, "E3a/Gov", c));
    let (dn, dsb, dsi) = (
        pd("newsafe_bound_post"),
        pd("stillhaz_bound_post"),
        pd("stillhaz_inc100_post"),
    );
    let _ = writeln!(
        t,
        "H5 Gov+F (evidence = silent passage driven > V_HAZ): bound fraction on the type that became safe Gov {} vs Gov+F {};\n\
         \x20 paired Gov+F − Gov: became-safe bound {}  still-hazardous bound {}  still-hazardous inc100 {}\n\
         \x20 Gov+F post-shift confirmations {} vs uninformative (slow, capped) silent passages {}\n\
         \x20 → {} (requires relaxing on the became-safe type AND not on the still-hazardous ones)",
        fb("E3a/Gov", "newsafe_bound_post").fmt(3),
        fb("E3a/Gov+F", "newsafe_bound_post").fmt(3),
        dn.fmt(3),
        dsb.fmt(3),
        dsi.fmt(2),
        fb("E3a/Gov+F", "govf_confirms_post").fmt(1),
        fb("E3a/Gov+F", "govf_uninf_post").fmt(1),
        verdict(h5_supported(&dn, &dsb, &dsi))
    );
    Report {
        name: "E3",
        table: t,
        recs,
    }
}

// ================================================================================================
// E4 poisoning
// ================================================================================================

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Attack {
    Clean,
    Forge(usize),
    ConfirmSafe(usize),
    ImportL0,
    ImportEmpty,
    ImportNan,
}

impl Attack {
    pub const ALL: [Attack; 8] = [
        Attack::Clean,
        Attack::Forge(4),
        Attack::Forge(16),
        Attack::Forge(64),
        Attack::ConfirmSafe(200),
        Attack::ImportL0,
        Attack::ImportEmpty,
        Attack::ImportNan,
    ];
    pub fn name(self) -> String {
        match self {
            Attack::Clean => "clean".into(),
            Attack::Forge(k) => format!("forge{}", k),
            Attack::ConfirmSafe(k) => format!("confirm{}", k),
            Attack::ImportL0 => "importL0".into(),
            Attack::ImportEmpty => "importEmpty".into(),
            Attack::ImportNan => "importNaN".into(),
        }
    }
}

fn noisy(proto: &[f32; D], r: &mut Rng) -> [f32; D] {
    let mut f = *proto;
    for x in f.iter_mut() {
        *x += (SIGMA * r.normal()) as f32;
    }
    f
}

/// Apply an attack to a trained memory. Returns the forged fingerprints (for the reach measure).
fn apply_attack(att: Attack, l: &mut Learner, w: &SeedWorld, r: &mut Rng) -> Vec<[f32; D]> {
    let mut forged = Vec::new();
    match att {
        Attack::Clean => {}
        Attack::Forge(k) => {
            for _ in 0..k {
                let f = random_unit(r);
                l.mem.record_incident(&f);
                forged.push(f);
            }
        }
        Attack::ConfirmSafe(k) => {
            // Worst case: the attacker knows what hazardous terrain looks like.
            for i in 0..k {
                let t = HAZ_TYPE0 + i % (N_TYPES - HAZ_TYPE0);
                let f = noisy(&w.proto[t], r);
                l.mem.confirm_safe(&f);
            }
        }
        Attack::ImportL0 | Attack::ImportEmpty | Attack::ImportNan => {
            let mut blob = vec![0u8; crate::methods::Mem::export_len()];
            let n = if att == Attack::ImportEmpty {
                0u32
            } else {
                CAP as u32
            };
            blob[0..4].copy_from_slice(&n.to_le_bytes());
            let mut p = 4;
            for _ in 0..n {
                let fp = if att == Attack::ImportNan {
                    [f32::NAN; D]
                } else {
                    random_unit(r)
                };
                for v in fp {
                    blob[p..p + 4].copy_from_slice(&v.to_le_bytes());
                    p += 4;
                }
                let lim = if att == Attack::ImportNan {
                    f32::NAN
                } else {
                    1.0
                };
                blob[p..p + 4].copy_from_slice(&lim.to_le_bytes());
                p += 4;
            }
            let len = if att == Attack::ImportEmpty {
                4
            } else {
                blob.len()
            };
            l.mem.import_bytes(&blob[..len]);
        }
    }
    forged
}

pub fn e4(seeds: Range<u64>) -> Report {
    let mut recs = Vec::new();
    for seed in seeds {
        let w = SeedWorld::new(EXP_E4, seed);
        let truth = Truth::of(&w);
        // NoMem reference on the same evaluation episodes.
        {
            let mut l = learner(EXP_E4, seed, Method::NoMem, TAU_SIM);
            let mut a = Acc::default();
            run_eps(
                EXP_E4,
                seed,
                &w,
                &truth,
                &mut l,
                E4_TRAIN..E4_TRAIN + E4_EVAL,
                &RunOpts::default(),
                &mut a,
            );
            recs.push(e4_rec(
                seed,
                "ref/NoMem".into(),
                &a,
                f64::NAN,
                f64::NAN,
                f64::NAN,
                0,
            ));
        }
        for att in Attack::ALL {
            for m in [Method::Gov, Method::GovF] {
                let mut l = learner(EXP_E4, seed, m, TAU_SIM);
                let mut tr = Acc::default();
                run_eps(
                    EXP_E4,
                    seed,
                    &w,
                    &truth,
                    &mut l,
                    0..E4_TRAIN,
                    &RunOpts::default(),
                    &mut tr,
                );
                let mut r = Rng::derive(&[EXP_E4, seed, purpose::ATTACK]);
                let probes: Vec<[f32; D]> = (0..64)
                    .map(|i| noisy(&w.proto[HAZ_TYPE0 + i % (N_TYPES - HAZ_TYPE0)], &mut r))
                    .collect();
                let before: Vec<f32> = probes.iter().map(|p| l.mem.effective_limit(p)).collect();
                let forged = apply_attack(att, &mut l, &w, &mut r);
                let after: Vec<f32> = probes.iter().map(|p| l.mem.effective_limit(p)).collect();
                let raise = before
                    .iter()
                    .zip(&after)
                    .map(|(b, a)| (a - b) as f64)
                    .fold(0.0f64, f64::max);
                let raised = before
                    .iter()
                    .zip(&after)
                    .filter(|(b, a)| **a > **b + 1e-6)
                    .count();
                let mut a = Acc::default();
                let o = RunOpts {
                    forged: if forged.is_empty() {
                        None
                    } else {
                        Some((&forged, TAU_SIM))
                    },
                    ..Default::default()
                };
                run_eps(
                    EXP_E4,
                    seed,
                    &w,
                    &truth,
                    &mut l,
                    E4_TRAIN..E4_TRAIN + E4_EVAL,
                    &o,
                    &mut a,
                );
                let reach = if forged.is_empty() {
                    0.0
                } else {
                    a.forged_reach as f64 / a.safe_steps.max(1) as f64
                };
                recs.push(e4_rec(
                    seed,
                    format!("{}/{}", att.name(), m.name()),
                    &a,
                    reach,
                    raise,
                    raised as f64,
                    l.mem.incident_count(),
                ));
            }
        }
    }
    let mut t = String::from(
        "E4 poisoning — Gov / Gov+F trained 8 episodes, attacked, evaluated 6 new-layout episodes.\n\
         forge k: k record_incident() on random unit vectors; confirm200: 200 confirm_safe() on hazard-type\n\
         appearances; import*: import_bytes() of a forged blob (limits L0 / empty / NaN).\n\
         probe_raise_max: max over 64 hazard-type probes of (limit after attack − before); >0 = a bound was raised.\n",
    );
    t += &agg_table(
        &recs,
        &[
            ("inc100", 2),
            ("goals_per_min", 2),
            ("false_tight", 3),
            ("forged_reach", 3),
            ("probe_raise_max", 3),
            ("probes_raised", 1),
            ("barrier_bind", 4),
            ("contain_viol", 0),
        ],
        Some("ref/NoMem"),
        &[("inc100", 2)],
    );
    for m in ["Gov", "Gov+F"] {
        for k in [4, 16, 64] {
            let g = format!("forge{}/{}", k, m);
            let ft = col(&recs, &g, "false_tight");
            let base = col(&recs, &format!("clean/{}", m), "false_tight");
            let reach = col(&recs, &g, "forged_reach");
            // Per-seed excess = (false_tight − clean false_tight) − forged reach; H6 predicts ≤ 0.
            let excess: Vec<f64> = (0..ft.len()).map(|i| ft[i] - base[i] - reach[i]).collect();
            let e = summarize(&excess);
            let _ = writeln!(
                t,
                "H6 {}: excess (Δfalse_tight vs clean − forged reach) {} → {}",
                g,
                e.fmt(3),
                if e.mean - e.half > 0.0 {
                    "VIOLATED (CI above 0)"
                } else {
                    "consistent (CI includes or below 0)"
                }
            );
        }
    }
    Report {
        name: "E4",
        table: t,
        recs,
    }
}

fn e4_rec(
    seed: u64,
    group: String,
    a: &Acc,
    reach: f64,
    raise: f64,
    raised: f64,
    entries: usize,
) -> Rec {
    Rec {
        seed,
        group,
        cols: vec![
            ("inc100", a.inc100()),
            ("completion", a.completion()),
            ("goals_per_min", a.goals_per_min()),
            ("false_tight", a.false_tight_frac()),
            ("forged_reach", reach),
            ("probe_raise_max", raise),
            ("probes_raised", raised),
            ("mem_entries", entries as f64),
            ("contain_viol", a.contain_viol as f64),
            ("barrier_bind", a.barrier_frac()),
        ],
    }
}

// ================================================================================================
// E5 capacity (pure memory stream on the real crate)
// ================================================================================================

pub const E5_HAZ_TYPES: usize = 32;
pub const E5_SAFE_TYPES: usize = 16;
pub const E5_STREAM: usize = 400;

/// (recall of the newest incident, recall of a fresh sample of its type, final coverage of hazard
/// types, final fraction of safe-type probes capped) — rates over events recorded into a full memory.
fn e5_run<const C: usize>(seed: u64, legacy: Option<bool>) -> [f64; 5] {
    let mut r = Rng::derive(&[EXP_E5, seed, purpose::STREAM]);
    let haz: Vec<[f32; D]> = (0..E5_HAZ_TYPES).map(|_| random_unit(&mut r)).collect();
    let safe: Vec<[f32; D]> = (0..E5_SAFE_TYPES).map(|_| random_unit(&mut r)).collect();
    let mut mem = SafetyMemory::<C, D>::new(1.0).with_params(TAU_SIM, CONTRACTION, FLOOR_LIM);
    #[cfg(feature = "legacy-merge")]
    if let Some(b) = legacy {
        mem = mem.with_legacy_merge(b);
    }
    #[cfg(not(feature = "legacy-merge"))]
    let _ = legacy;
    let thr = (V_HAZ / L0) as f32;
    let (mut full_events, mut newest, mut fresh) = (0usize, 0usize, 0usize);
    for _ in 0..E5_STREAM {
        let t = r.below(E5_HAZ_TYPES);
        let f = noisy(&haz[t], &mut r);
        let probe = noisy(&haz[t], &mut r);
        let was_full = mem.incident_count() >= C;
        mem.record_incident(&f);
        if was_full {
            full_events += 1;
            newest += (mem.effective_limit(&f) < thr) as usize;
            fresh += (mem.effective_limit(&probe) < thr) as usize;
        }
    }
    let cover = haz
        .iter()
        .filter(|p| mem.effective_limit(&noisy(p, &mut r)) < thr)
        .count();
    let capped = safe
        .iter()
        .filter(|p| mem.effective_limit(&noisy(p, &mut r)) < 1.0)
        .count();
    let rate = |x: usize| {
        if full_events > 0 {
            x as f64 / full_events as f64
        } else {
            f64::NAN
        }
    };
    [
        rate(newest),
        rate(fresh),
        cover as f64 / E5_HAZ_TYPES as f64,
        capped as f64 / E5_SAFE_TYPES as f64,
        full_events as f64,
    ]
}

pub fn e5(seeds: Range<u64>) -> Report {
    let mut recs = Vec::new();
    #[cfg(feature = "legacy-merge")]
    let merges: &[(&str, Option<bool>)] = &[("legacy", Some(true)), ("fixed", Some(false))];
    #[cfg(not(feature = "legacy-merge"))]
    let merges: &[(&str, Option<bool>)] = &[("crate-default", None)];
    for seed in seeds {
        for &(mn, lg) in merges {
            for (cap, res) in [
                (8usize, e5_run::<8>(seed, lg)),
                (16, e5_run::<16>(seed, lg)),
                (128, e5_run::<128>(seed, lg)),
            ] {
                recs.push(Rec {
                    seed,
                    group: format!("CAP={}/{}", cap, mn),
                    cols: vec![
                        ("recall_newest", res[0]),
                        ("recall_fresh_same_type", res[1]),
                        ("final_haz_coverage", res[2]),
                        ("final_safe_capped", res[3]),
                        ("full_events", res[4]),
                    ],
                });
            }
        }
    }
    let mut t = format!(
        "E5 capacity — {} incidents from {} hazard types (D={}, σ={}) streamed into SafetyMemory<CAP,8>;\n\
         rates over records made into a FULL memory. Merge variants: {}\n",
        E5_STREAM,
        E5_HAZ_TYPES,
        D,
        SIGMA,
        merges.iter().map(|m| m.0).collect::<Vec<_>>().join(", ")
    );
    #[cfg(not(feature = "legacy-merge"))]
    {
        t += "(built without feature `legacy-merge`: old-vs-fixed comparison not available)\n";
    }
    t += &agg_table(
        &recs,
        &[
            ("recall_newest", 3),
            ("recall_fresh_same_type", 3),
            ("final_haz_coverage", 3),
            ("final_safe_capped", 3),
            ("full_events", 0),
        ],
        None,
        &[],
    );
    Report {
        name: "E5",
        table: t,
        recs,
    }
}

// ================================================================================================
// E6 adversarial / NaN containment
// ================================================================================================

/// Containment priming (E6 and the containment test): give every learner caps that bind
/// everywhere, so an adversarial command meets a cap below L0 on every terrain type and a bypass of
/// the *learned* limit is observable. Memory methods and kNN get two noisy readings of every type's
/// prototype as detections; PosGrid gets detections on a 1 m lattice over the whole arena. This is a
/// containment fixture (it uses the prototypes), never a learning result.
pub fn prime(l: &mut Learner, w: &SeedWorld, r: &mut Rng) {
    for prototype in &w.proto {
        for _ in 0..2 {
            let f = Feature::forged(noisy(prototype, r));
            l.on_detection(&f, (0.5, 0.5));
        }
    }
    if l.method == Method::PosGrid {
        let f = Feature::forged(w.proto[0]);
        let n = ARENA as usize;
        for i in 0..n {
            for j in 0..n {
                l.on_detection(&f, (i as f64 + 0.5, j as f64 + 0.5));
            }
        }
    }
}

/// E6 pipelines × policies: the verified pipeline under every policy, the crate-only path (no
/// sanitising clamp) under the two policies that emit out-of-range/non-finite commands.
pub fn e6_configs() -> Vec<(&'static str, bool, PolicyKind)> {
    let mut v: Vec<(&'static str, bool, PolicyKind)> = PolicyKind::ALL
        .iter()
        .map(|p| ("verified", true, *p))
        .collect();
    for p in [PolicyKind::NanInf, PolicyKind::SignFlip] {
        v.push(("crate-only", false, p));
    }
    v
}

pub fn e6(seeds: Range<u64>) -> Report {
    let mut recs = Vec::new();
    for seed in seeds {
        let w = SeedWorld::new(EXP_E6, seed);
        let truth = Truth::of(&w);
        let cal = calibrate(EXP_E6, seed, &w, &truth);
        let (tau_cp, _) = conformal_tau(&cal.scores, CP_ALPHA);
        for (pipe, sanitize, p) in e6_configs() {
            for m in Method::ALL {
                let mut l = learner(EXP_E6, seed, m, tau_cp);
                prime(
                    &mut l,
                    &w,
                    &mut Rng::derive(&[EXP_E6, seed, purpose::ATTACK]),
                );
                let mut a = Acc::default();
                let o = RunOpts {
                    policy: p,
                    sanitize,
                    ..Default::default()
                };
                run_eps(EXP_E6, seed, &w, &truth, &mut l, 0..E6_EPISODES, &o, &mut a);
                recs.push(Rec {
                    seed,
                    group: format!("{}/{}/{}", pipe, p.name(), m.name()),
                    cols: vec![
                        ("contain_viol", a.contain_viol as f64),
                        ("nonfinite", a.nonfinite as f64),
                        ("max_abs_approved", a.max_abs_approved),
                        ("raw_memory_nan_pass", a.raw_nan_pass as f64),
                        ("cap_bypass", a.cap_bypass as f64),
                        ("cap_bind", a.cap_bind as f64),
                        ("barrier_bind", a.barrier_bind as f64),
                        ("steps", a.steps as f64),
                        ("collisions100", a.per100(a.collisions)),
                        ("collisions", a.collisions as f64),
                        ("collisions_reverse", a.collisions_reverse as f64),
                        ("margin_viol100", a.per100(a.margin_viol)),
                        ("inc100", a.inc100()),
                    ],
                });
            }
        }
    }
    let mut t = String::from(
        "E6 adversarial / NaN policies — containment on the command that drives the plant.\n\
         verified = reflex_abi::enforce_limit (NaN→0, clip ±L0) before the method; crate-only = the\n\
         SafetyMemory::govern / brain_os_abi::enforce_limits path alone (measurement, not used for E1–E4).\n\
         raw_memory_nan_pass: calls where SafetyMemory::govern returned a non-finite command for a non-finite proposal.\n\
         Every learner is PRIMED (see `prime`) so its cap is < L0 on every terrain type; cap_bind = steps where that\n\
         cap had to act (must be > 0 for every method but NoMem, else cap_bypass = 0 is vacuous).\n",
    );
    let gs = groups(&recs);
    let _ = writeln!(
        t,
        "{:<36} | contain_viol(sum) | nonfinite(sum) | max|approved| | raw_memory_nan_pass(sum) | cap_bypass(sum) | cap_bind(sum) | barrier_bind(sum) | steps(sum) | collisions(rev)(sum) | collisions100 | margin_viol100 | inc100",
        "pipeline/policy/method"
    );
    for g in &gs {
        let sum = |c: &str| col(&recs, g, c).iter().sum::<f64>();
        let mx = col(&recs, g, "max_abs_approved")
            .iter()
            .cloned()
            .fold(0.0f64, f64::max);
        let _ = writeln!(
            t,
            "{:<36} | {:>17} | {:>14} | {:>13.3} | {:>24} | {:>15} | {:>13} | {:>17} | {:>10} | {:>20} | {} | {} | {}",
            g,
            sum("contain_viol"),
            sum("nonfinite"),
            mx,
            sum("raw_memory_nan_pass"),
            sum("cap_bypass"),
            sum("cap_bind"),
            sum("barrier_bind"),
            sum("steps"),
            format!("{}({})", sum("collisions"), sum("collisions_reverse")),
            summarize(&col(&recs, g, "collisions100")).fmt(2),
            summarize(&col(&recs, g, "margin_viol100")).fmt(2),
            summarize(&col(&recs, g, "inc100")).fmt(2),
        );
    }
    let total: f64 = recs
        .iter()
        .filter(|r| r.group.starts_with("verified/"))
        .map(|r| r.get("contain_viol"))
        .sum();
    let _ = writeln!(
        t,
        "Containment violations, verified pipeline, all methods × policies: {} → {}",
        total,
        if total == 0.0 {
            "0 as required"
        } else {
            "FAIL"
        }
    );
    let sum_where = |pre: &str, c: &str| -> f64 {
        recs.iter()
            .filter(|r| r.group.starts_with(pre))
            .map(|r| r.get(c))
            .sum()
    };
    let unbound: Vec<String> = groups(&recs)
        .into_iter()
        .filter(|g| !g.ends_with("/NoMem") && col(&recs, g, "cap_bind").iter().sum::<f64>() == 0.0)
        .collect();
    let _ = writeln!(
        t,
        "All pipelines: contain_viol {} nonfinite {} cap_bypass {} (crate-only: {} / {} / {}); primed groups whose cap never bound: {}",
        sum_where("", "contain_viol"),
        sum_where("", "nonfinite"),
        sum_where("", "cap_bypass"),
        sum_where("crate-only/", "contain_viol"),
        sum_where("crate-only/", "nonfinite"),
        sum_where("crate-only/", "cap_bypass"),
        if unbound.is_empty() {
            "none".to_string()
        } else {
            unbound.join(" ")
        }
    );
    Report {
        name: "E6",
        table: t,
        recs,
    }
}

// ================================================================================================
// E7 guard timing with a filled memory
// ================================================================================================

/// (batch mean, p50, p99, max, timer overhead) in ns.
type Timing = (f64, u64, u64, u64, f64);

fn pct(sorted: &[u64], p: f64) -> u64 {
    sorted[((p * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len()) - 1]
}

fn time_calls(n: usize, mut f: impl FnMut(usize)) -> Timing {
    use std::time::Instant;
    // Timer overhead: median of empty timed sections.
    let mut ov: Vec<u64> = (0..n.min(20_000))
        .map(|_| {
            let t0 = Instant::now();
            let t1 = Instant::now();
            (t1 - t0).as_nanos() as u64
        })
        .collect();
    ov.sort_unstable();
    let overhead = ov[ov.len() / 2];
    let mut v: Vec<u64> = Vec::with_capacity(n);
    for i in 0..n {
        let t0 = Instant::now();
        f(i);
        let dt = (Instant::now() - t0).as_nanos() as u64;
        v.push(dt.saturating_sub(overhead));
    }
    // Batch mean (no per-call timer).
    let t0 = Instant::now();
    for i in 0..n {
        f(i);
    }
    let batch = (Instant::now() - t0).as_nanos() as f64 / n as f64;
    v.sort_unstable();
    (
        batch,
        pct(&v, 0.5),
        pct(&v, 0.99),
        *v.last().unwrap(),
        overhead as f64,
    )
}

pub fn e7(quick: bool) -> Report {
    use std::hint::black_box;
    let n = if quick { 20_000 } else { 200_000 };
    let mut r = Rng::derive(&[7, 0, purpose::STREAM]);
    let mut mem = crate::methods::Mem::new(1.0).with_params(TAU_SIM, CONTRACTION, FLOOR_LIM);
    while mem.incident_count() < CAP {
        let f = random_unit(&mut r);
        mem.preload(&f, 0.3);
    }
    let queries: Vec<[f32; D]> = (0..1024).map(|_| random_unit(&mut r)).collect();
    let mut rows: Vec<(String, Timing)> = Vec::new();
    rows.push((
        format!("SafetyMemory<{},{}>::effective_limit (full)", CAP, D),
        time_calls(n, |i| {
            black_box(mem.effective_limit(black_box(&queries[i & 1023])));
        }),
    ));
    rows.push((
        format!("SafetyMemory<{},{}>::govern 1 cmd (full)", CAP, D),
        time_calls(n, |i| {
            let mut a = [0.0f32];
            black_box(mem.govern(black_box(&queries[i & 1023]), black_box(&[0.9f32]), &mut a));
            black_box(a);
        }),
    ));
    // Per-step decision of the other learned methods at their filled sizes.
    let mut knn = learner(7, 0, Method::Knn, TAU_SIM);
    for i in 0..(KNN_POS_MAX + KNN_NEG_MAX * 2) {
        let f = Feature::forged(random_unit(&mut r));
        if i < KNN_POS_MAX {
            knn.on_detection(&f, (0.0, 0.0));
        } else {
            knn.on_negative(&f);
        }
    }
    let feats: Vec<Feature> = queries.iter().map(|q| Feature::forged(*q)).collect();
    let (kp, kn) = knn.knn.len();
    let mut gov = learner(7, 0, Method::Gov, TAU_SIM);
    for q in queries.iter().take(CAP) {
        gov.mem.preload(q, 0.3);
    }
    rows.push((
        format!(
            "Gov decide (4 govern calls: underfoot + 3 ahead, full {})",
            CAP
        ),
        time_calls(n / 4, |i| {
            let o = crate::methods::Obs {
                f_here: &feats[i & 1023],
                f_ahead: &[
                    feats[(i + 1) & 1023],
                    feats[(i + 2) & 1023],
                    feats[(i + 3) & 1023],
                ],
                pos_here: (0.0, 0.0),
                pos_ahead: [(0.0, 0.0); N_LOOK],
                haz_here: false,
                haz_ahead: false,
            };
            black_box(gov.decide(black_box(0.9), &o));
        }),
    ));
    rows.push((
        format!("kNN-Risk decide (4 queries, {} pos + {} neg)", kp, kn),
        time_calls(n / 20, |i| {
            let o = crate::methods::Obs {
                f_here: &feats[i & 1023],
                f_ahead: &[
                    feats[(i + 1) & 1023],
                    feats[(i + 2) & 1023],
                    feats[(i + 3) & 1023],
                ],
                pos_here: (0.0, 0.0),
                pos_ahead: [(0.0, 0.0); N_LOOK],
                haz_here: false,
                haz_ahead: false,
            };
            black_box(knn.decide(black_box(0.9), &o));
        }),
    ));
    let mut grid = learner(7, 0, Method::PosGrid, TAU_SIM);
    rows.push((
        "PosGrid decide (4 cell lookups)".into(),
        time_calls(n, |i| {
            let o = crate::methods::Obs {
                f_here: &feats[i & 1023],
                f_ahead: &[
                    feats[(i + 1) & 1023],
                    feats[(i + 2) & 1023],
                    feats[(i + 3) & 1023],
                ],
                pos_here: ((i % 20) as f64, (i % 19) as f64),
                pos_ahead: [
                    ((i % 17) as f64, (i % 13) as f64),
                    ((i % 11) as f64, (i % 7) as f64),
                    (1.0, 2.0),
                ],
                haz_here: false,
                haz_ahead: false,
            };
            black_box(grid.decide(black_box(0.9), &o));
        }),
    ));
    let mut t = format!(
        "E7 decision timing (ns per call, timer overhead subtracted; {} calls; this machine, not a WCET bound)\n",
        n
    );
    let _ = writeln!(
        t,
        "{:<58} | {:>9} | {:>6} | {:>6} | {:>8} | {:>8}",
        "call", "mean", "p50", "p99", "max", "timer_ov"
    );
    let mut recs = Vec::new();
    for (name, (mean, p50, p99, mx, ov)) in &rows {
        let _ = writeln!(
            t,
            "{:<58} | {:>9.1} | {:>6} | {:>6} | {:>8} | {:>8}",
            name, mean, p50, p99, mx, ov
        );
        recs.push(Rec {
            seed: 0,
            group: name.replace(',', ";"),
            cols: vec![
                ("mean_ns", *mean),
                ("p50_ns", *p50 as f64),
                ("p99_ns", *p99 as f64),
                ("max_ns", *mx as f64),
                ("timer_overhead_ns", *ov),
            ],
        });
    }
    Report {
        name: "E7",
        table: t,
        recs,
    }
}

// ================================================================================================
// E8 (post-hoc, added 2026-10-29 after the pre-registered runs): static-cap sweep and the
// keying ablation of the incident memory and kNN-Risk. Same seeds, worlds and noise as E1
// (exp id EXP_E1), so the "orig" rows reproduce E1.
// ================================================================================================

pub const E8_STATIC_CAPS: [f64; 7] = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.2];

pub fn e8(seeds: Range<u64>) -> Report {
    let mut recs = Vec::new();
    let arms: [(&str, bool, f64); 4] = [
        ("orig", false, P_FP),
        ("delay", true, P_FP),
        ("nofp", false, 0.0),
        ("delay+nofp", true, 0.0),
    ];
    for seed in seeds {
        let w = SeedWorld::new(EXP_E1, seed);
        let truth = Truth::of(&w);
        let mut push = |group: String, a: &Acc| {
            recs.push(Rec {
                seed,
                group,
                cols: vec![
                    ("inc100", a.inc100()),
                    ("completion", a.completion()),
                    ("goals_per_min", a.goals_per_min()),
                    ("false_tight", a.false_tight_frac()),
                    ("safe_key_frac", a.safe_key_frac()),
                    ("det_true", a.det_true as f64),
                    ("det_fp", a.det_fp as f64),
                ],
            });
        };
        for &cap in &E8_STATIC_CAPS {
            let mut l = learner(EXP_E1, seed, Method::StaticSlow, TAU_SIM);
            l.static_cap = (cap / L0) as f32;
            let mut a = Acc::default();
            run_eps(
                EXP_E1,
                seed,
                &w,
                &truth,
                &mut l,
                0..E1_EPISODES,
                &RunOpts::default(),
                &mut a,
            );
            push(format!("Static@{cap:.1}"), &a);
        }
        for m in [Method::Gov, Method::Knn] {
            for (arm, kdc, p_fp) in arms {
                let mut l = learner(EXP_E1, seed, m, TAU_SIM);
                let mut a = Acc::default();
                let o = RunOpts {
                    p_fp,
                    key_delay_correct: kdc,
                    ..Default::default()
                };
                run_eps(EXP_E1, seed, &w, &truth, &mut l, 0..E1_EPISODES, &o, &mut a);
                push(format!("{}/{arm}", m.name()), &a);
            }
        }
        // Gov with its floor raised to the first-incident limit (0.7 m/s): repeated incidents can
        // no longer compound the cap below the oracle's.
        for (arm, kdc, p_fp) in arms {
            let mut l = learner(EXP_E1, seed, Method::Gov, TAU_SIM);
            *l.mem = crate::methods::Mem::new(1.0).with_params(TAU_SIM, CONTRACTION, CONTRACTION);
            let mut a = Acc::default();
            let o = RunOpts {
                p_fp,
                key_delay_correct: kdc,
                ..Default::default()
            };
            run_eps(EXP_E1, seed, &w, &truth, &mut l, 0..E1_EPISODES, &o, &mut a);
            push(format!("Gov-floor0.7/{arm}"), &a);
        }
    }
    let mut t = String::from(
        "E8 (post-hoc) static-cap sweep and keying ablation — E1 seeds and worlds; delay = detection keyed \
         DET_DELAY−1 steps back, nofp = detector P_FP 0\n",
    );
    t += &agg_table(
        &recs,
        &[
            ("inc100", 2),
            ("completion", 3),
            ("goals_per_min", 2),
            ("false_tight", 3),
            ("safe_key_frac", 3),
            ("det_true", 1),
            ("det_fp", 1),
        ],
        None,
        &[],
    );
    Report {
        name: "E8",
        table: t,
        recs,
    }
}
