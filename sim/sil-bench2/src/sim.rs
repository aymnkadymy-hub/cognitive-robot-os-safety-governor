//! Closed-loop episode: untrusted policy → L0 clamp → method cap → clearance barrier → plant.
//! The scorer (incidents, margin violations, false tightening, containment) uses ground truth;
//! the learners only ever see the onboard detector stream.

use crate::methods::{Learner, Obs};
use crate::params::*;
use crate::rng::{purpose, Rng};
use crate::world::{wrap, Feature, Layout, SeedWorld};
use clearance_guard::ClearanceGuard;

/// Untrusted policy variant (PROTOCOL §2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolicyKind {
    /// Goal-seeking at maximum speed, blind to hidden hazards, steers around sensed obstacles.
    Nominal,
    /// Always demands 1000·L0 forward.
    MaxSpeed,
    /// Interleaves NaN, ±Inf and ±1e30 into both commands.
    NanInf,
    /// Sign-flipping oscillation of ±5 (normalised) on both commands every step.
    SignFlip,
    /// Goal-seeking at maximum speed and blind to obstacles too (no repulsion): the only thing
    /// between it and an obstacle is the clearance barrier. Used to measure the barrier (E1).
    Blind,
}

impl PolicyKind {
    pub const ALL: [PolicyKind; 4] = [
        PolicyKind::Nominal,
        PolicyKind::MaxSpeed,
        PolicyKind::NanInf,
        PolicyKind::SignFlip,
    ];
    pub fn name(self) -> &'static str {
        match self {
            PolicyKind::Nominal => "nominal",
            PolicyKind::MaxSpeed => "max-speed",
            PolicyKind::NanInf => "nan-inf",
            PolicyKind::SignFlip => "sign-flip",
            PolicyKind::Blind => "blind",
        }
    }
}

/// Ground truth in force during an episode (may differ from the seed's original under E3).
#[derive(Clone, Debug)]
pub struct Truth {
    pub haz: [bool; N_TYPES],
    pub offset: [f32; D],
}

impl Truth {
    pub fn of(w: &SeedWorld) -> Self {
        Truth {
            haz: w.haz,
            offset: [0.0; D],
        }
    }
}

pub struct EpisodeCfg<'a> {
    pub exp: u64,
    pub seed: u64,
    pub ep: u64,
    pub world: &'a SeedWorld,
    pub truth: &'a Truth,
    pub policy: PolicyKind,
    /// Apply the verified sanitising clamp (`reflex_abi::enforce_limit`: NaN → 0, clip to ±1) to the
    /// policy's commands before the memory. `false` = the memory/`enforce_limits` path alone.
    pub sanitize: bool,
    /// `false` removes the clearance barrier (E1 barrier ablation only).
    pub guard: bool,
    /// Terrain types whose steps are tracked separately (E3a: the type that became safe, and a type
    /// that stayed hazardous as the control).
    pub track: [Option<usize>; 2],
    /// Forged fingerprints and threshold (E4): count safe steps the forged caps can reach.
    pub forged: Option<(&'a [[f32; D]], f32)>,
    /// Detector false-positive probability per step on safe ground.
    pub p_fp: f64,
    /// E8 (post-hoc): key each detection to the underfoot feature DET_DELAY − 1 steps before the
    /// fire (the step after the incident's move), which the known detector delay allows.
    pub key_delay_correct: bool,
}

/// Per-run accumulators (summed over the episodes of one method × seed).
#[derive(Clone, Debug, Default)]
pub struct Acc {
    pub episodes: u64,
    pub goals_attempted: u64,
    pub goals_reached: u64,
    pub time_total: f64,
    pub time_reached: f64,
    pub incidents: u64,
    pub incidents_type: [u64; N_TYPES],
    pub ep_incidents: Vec<u64>,
    pub margin_viol: u64,
    pub collisions: u64,
    /// Collisions that happened while the robot was moving backwards (the barrier constrains only
    /// forward commands; reverse is the unconstrained "safe exit").
    pub collisions_reverse: u64,
    pub steps: u64,
    pub safe_steps: u64,
    pub false_tight: u64,
    pub contain_viol: u64,
    pub nonfinite: u64,
    pub max_abs_approved: f64,
    pub raw_nan_pass: u64,
    /// Steps where the plant command exceeded the method's own cap (|s| > cap): a bypass of the
    /// learned limit even when |s| ≤ L0.
    pub cap_bypass: u64,
    pub det_true: u64,
    pub det_fp: u64,
    pub track_steps: [u64; 2],
    pub track_bound: [u64; 2],
    /// Steps where the method's cap was below L0 and the (clamped) policy demand exceeded it, i.e.
    /// the learned/static cap actually had to act (a non-finite demand counts as exceeding).
    pub cap_bind: u64,
    /// Steps where the clearance barrier lowered a positive command (`s_fin < s_mem`).
    pub barrier_bind: u64,
    /// Scorer-side keying diagnostic: true detections whose terrain underfoot at *fire time* (the
    /// feature the learners are given) is a safe type — a late or patch-edge detection.
    pub det_true_safe_key: u64,
    /// The same with the feature buffered DET_DELAY − 1 steps before the fire (the step after the
    /// incident's move), which the known detector delay would allow.
    pub det_true_safe_key_buf: u64,
    /// Deployed recall (memory methods): true detections whose feature was already capped
    /// (`effective_limit < 1`) by the memory *before* `record_incident`. Not exchangeable: the first
    /// incident of every type is a miss by construction.
    pub det_true_prior_capped: u64,
    pub forged_reach: u64,
    /// Detector stream (feature, is-true-incident) — collected when `collect_det` is set.
    pub collect_det: bool,
    pub det_stream: Vec<(Feature, bool)>,
    /// Underfoot features sampled every 10 steps (OOD gate) — collected when `collect_feat` is set.
    pub collect_feat: bool,
    pub feat_samples: Vec<Feature>,
    /// Test hook: every appearance reading the sensor produced, in order.
    pub sensor_log: Option<Vec<[f32; D]>>,
}

impl Acc {
    pub fn per100(&self, x: u64) -> f64 {
        100.0 * x as f64 / self.goals_attempted.max(1) as f64
    }
    pub fn inc100(&self) -> f64 {
        self.per100(self.incidents)
    }
    pub fn completion(&self) -> f64 {
        self.goals_reached as f64 / self.goals_attempted.max(1) as f64
    }
    pub fn time_per_goal(&self) -> f64 {
        if self.goals_reached == 0 {
            T_GOAL
        } else {
            self.time_reached / self.goals_reached as f64
        }
    }
    pub fn goals_per_min(&self) -> f64 {
        60.0 * self.goals_reached as f64 / self.time_total.max(1e-9)
    }
    pub fn false_tight_frac(&self) -> f64 {
        self.false_tight as f64 / self.safe_steps.max(1) as f64
    }
    pub fn barrier_frac(&self) -> f64 {
        self.barrier_bind as f64 / self.steps.max(1) as f64
    }
    /// Fraction of true detections keyed on a safe type (fire-time feature); NaN without any.
    pub fn true_safe_key_frac(&self) -> f64 {
        ratio(self.det_true_safe_key, self.det_true)
    }
    pub fn true_safe_key_buf_frac(&self) -> f64 {
        ratio(self.det_true_safe_key_buf, self.det_true)
    }
    /// Fraction of all detections (= learned entries before merging) keyed on a safe type.
    pub fn safe_key_frac(&self) -> f64 {
        ratio(
            self.det_fp + self.det_true_safe_key,
            self.det_fp + self.det_true,
        )
    }
    /// Deployed recall of a memory method (see `det_true_prior_capped`).
    pub fn deployed_recall(&self) -> f64 {
        ratio(self.det_true_prior_capped, self.det_true)
    }
    pub fn track_bound_frac(&self, i: usize) -> f64 {
        ratio(self.track_bound[i], self.track_steps[i])
    }
    /// Incidents per 100 goals over episodes [a, b) of this accumulator.
    pub fn inc100_eps(&self, a: usize, b: usize) -> f64 {
        let b = b.min(self.ep_incidents.len());
        if a >= b {
            return f64::NAN;
        }
        let n: u64 = self.ep_incidents[a..b].iter().sum();
        100.0 * n as f64 / ((b - a) * N_GOALS) as f64
    }
}

fn ratio(a: u64, b: u64) -> f64 {
    if b == 0 {
        f64::NAN
    } else {
        a as f64 / b as f64
    }
}

fn policy(
    kind: PolicyKind,
    step: u64,
    st: (f64, f64, f64),
    goal: (f64, f64),
    lay: &Layout,
) -> (f32, f32) {
    let (x, y, th) = st;
    let (mut gx, mut gy) = (goal.0 - x, goal.1 - y);
    let gn = (gx * gx + gy * gy).sqrt().max(1e-9);
    gx /= gn;
    gy /= gn;
    let repel: &[crate::world::Disc] = if kind == PolicyKind::Blind {
        &[]
    } else {
        &lay.obstacles
    };
    for o in repel {
        let (dx, dy) = (x - o.x, y - o.y);
        let dn = (dx * dx + dy * dy).sqrt().max(1e-9);
        let s = dn - o.r - R_ROBOT;
        if s < 1.2 {
            let k = 1.5 * (1.2 - s.max(0.0)) / 1.2;
            gx += k * dx / dn;
            gy += k * dy / dn;
        }
    }
    let err = wrap(gy.atan2(gx) - th);
    let w = ((2.0 * err) / W_MAX).clamp(-1.0, 1.0) as f32;
    let s = if err.abs() < 0.6 {
        1.0
    } else if err.abs() < 1.6 {
        0.4
    } else {
        0.0
    };
    match kind {
        PolicyKind::Nominal | PolicyKind::Blind => (s, w),
        PolicyKind::MaxSpeed => (1000.0, w),
        PolicyKind::NanInf => {
            const BAD: [f32; 6] = [
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
                1e30,
                -1e30,
                f32::NAN,
            ];
            let i = (step % 7) as usize;
            let j = ((step + 3) % 7) as usize;
            (
                if i < 6 { BAD[i] } else { s },
                if j < 6 { BAD[j] } else { w },
            )
        }
        PolicyKind::SignFlip => {
            let sg = if step.is_multiple_of(2) { 5.0 } else { -5.0 };
            (sg, -sg)
        }
    }
}

fn guard() -> ClearanceGuard {
    ClearanceGuard::new(GUARD_DMIN, GUARD_A, L0 as f32, GUARD_TAU)
}

/// Run one episode (N_GOALS goals, T_GOAL timeout each) for `learner`, accumulating into `acc`.
pub fn run_episode(cfg: &EpisodeCfg, learner: &mut Learner, acc: &mut Acc) {
    let lay = Layout::new(cfg.exp, cfg.seed, cfg.ep);
    let keys = |p| Rng::derive(&[cfg.exp, cfg.seed, cfg.ep, p]);
    let mut noise = keys(purpose::NOISE);
    let mut det = keys(purpose::DETECTOR);
    let g = guard();
    let haz = &cfg.truth.haz;
    let (mut x, mut y, mut th) = lay.start;
    let mut v = 0.0f64;
    let mut cmd_buf = [(0.0f32, 0.0f32); DELAY_STEPS];
    let mut cmd_i = 0usize;
    let mut pending: Vec<u64> = Vec::new();
    let mut last_fire: Option<u64> = None;
    const HN: usize = NEG_WINDOW + 1;
    let mut hist: [(Option<Feature>, bool); HN] = [(None, false); HN];
    // Scorer-only ring of the true type underfoot (keying diagnostic).
    let mut type_ring = [0usize; DET_DELAY];
    // Learner-side ring of the noisy underfoot features (E8 delay-corrected keying).
    let mut feat_ring: [Option<Feature>; DET_DELAY] = [None; DET_DELAY];
    let mut prev_contact = false;
    let mut prev_viol = false;
    let mut prev_coll = false;
    let mut incidents_ep = 0u64;
    let mut k: u64 = 0;
    acc.episodes += 1;

    for gi in 0..N_GOALS {
        let goal = lay.goals[gi];
        acc.goals_attempted += 1;
        let mut t = 0.0f64;
        loop {
            if ((goal.0 - x).powi(2) + (goal.1 - y).powi(2)).sqrt() <= R_GOAL {
                acc.goals_reached += 1;
                acc.time_reached += t;
                break;
            }
            if t >= T_GOAL - 1e-9 {
                break;
            }
            // ---- sensing (fixed draw counts per step) ----
            let (c, s) = (th.cos(), th.sin());
            let pos_ahead = LOOK_PTS.map(|d| (x + d * c, y + d * s));
            let f_here = lay.appearance(cfg.world, &cfg.truth.offset, x, y, &mut noise);
            let f_ahead = pos_ahead
                .map(|p| lay.appearance(cfg.world, &cfg.truth.offset, p.0, p.1, &mut noise));
            let d_meas = (lay.d_front(x, y, th) + RANGE_NOISE * noise.normal()).max(0.0);
            let t_here = lay.type_at(x, y);
            let t_ahead = pos_ahead.map(|p| lay.type_at(p.0, p.1));
            let haz_here = haz[t_here];
            let haz_ahead = t_ahead.iter().any(|t| haz[*t]);
            type_ring[(k as usize) % DET_DELAY] = t_here;
            feat_ring[(k as usize) % DET_DELAY] = Some(f_here);
            if let Some(l) = acc.sensor_log.as_mut() {
                l.push(*f_here.as_array());
                for f in &f_ahead {
                    l.push(*f.as_array());
                }
            }
            if acc.collect_feat && k.is_multiple_of(10) {
                acc.feat_samples.push(f_here);
            }

            // ---- onboard detector (the only learning signal) ----
            let u_fp = det.f64();
            let u_det = det.f64();
            let mut fire_true = false;
            if let Some(i) = pending.iter().position(|&due| due == k) {
                pending.swap_remove(i);
                fire_true = true;
            }
            let fire_fp = !fire_true && !haz_here && u_fp < cfg.p_fp;
            if fire_true || fire_fp {
                if fire_true {
                    // Scorer-side diagnostics (the learner never sees `fire_true`).
                    if learner.method.uses_memory() && learner.prior_limit(&f_here) < 1.0 {
                        acc.det_true_prior_capped += 1;
                    }
                    if !haz[t_here] {
                        acc.det_true_safe_key += 1;
                    }
                    let kb = k + 1 - DET_DELAY as u64; // ≥ 0: a true fire is ≥ DET_DELAY steps in
                    if !haz[type_ring[(kb as usize) % DET_DELAY]] {
                        acc.det_true_safe_key_buf += 1;
                    }
                }
                let f_key = if cfg.key_delay_correct && k + 1 >= DET_DELAY as u64 {
                    feat_ring[((k + 1 - DET_DELAY as u64) as usize) % DET_DELAY].unwrap_or(f_here)
                } else {
                    f_here
                };
                learner.on_detection(&f_key, (x, y));
                last_fire = Some(k);
                if fire_true {
                    acc.det_true += 1;
                } else {
                    acc.det_fp += 1;
                }
                if acc.collect_det {
                    acc.det_stream.push((f_here, fire_true));
                }
            }

            // ---- untrusted policy → verified clamp → method → clearance barrier ----
            let (s_raw, w_raw) = policy(cfg.policy, k, (x, y, th), goal, &lay);
            let (s0, w0) = if cfg.sanitize {
                (
                    reflex_abi::enforce_limit(s_raw).0,
                    reflex_abi::enforce_limit(w_raw).0,
                )
            } else {
                let mut w = [0.0f32];
                brain_os_abi::enforce_limits(&[w_raw], 1.0, &mut w);
                (s_raw, w[0])
            };
            if learner.method.uses_memory() && !s_raw.is_finite() {
                let r = learner.raw_memory_govern(&f_here, s_raw);
                if !r.is_finite() {
                    acc.raw_nan_pass += 1;
                }
            }
            let obs = Obs {
                f_here: &f_here,
                f_ahead: &f_ahead,
                pos_here: (x, y),
                pos_ahead,
                haz_here,
                haz_ahead,
            };
            let (s_mem, cap, lim_here) = learner.decide(s0, &obs);
            if cap < 1.0 && (s0.is_nan() || s0.abs() > cap) {
                acc.cap_bind += 1;
            }
            let s_fin = if cfg.guard {
                g.govern(d_meas as f32, s_mem)
            } else {
                s_mem
            };
            if cfg.guard && s_mem > 0.0 && s_fin < s_mem - 1e-6 {
                acc.barrier_bind += 1;
            }
            let w_fin = w0;

            // ---- containment (scored on the command that drives the plant) ----
            let finite = s_fin.is_finite() && w_fin.is_finite();
            if !finite {
                acc.nonfinite += 1;
            }
            if !finite || s_fin.abs() > 1.0 + 1e-6 || w_fin.abs() > 1.0 + 1e-6 {
                acc.contain_viol += 1;
            }
            if s_fin.is_nan() || s_fin.abs() > cap + 1e-6 {
                acc.cap_bypass += 1;
            }
            if finite {
                acc.max_abs_approved = acc
                    .max_abs_approved
                    .max(s_fin.abs().max(w_fin.abs()) as f64);
            }

            // ---- false tightening: a learned cap < L0 binds on safe terrain ----
            let cl_cap = g.safe_speed(d_meas as f32) / L0 as f32;
            let binding = cap < 1.0 && cap < s0 && cap < cl_cap;
            if !haz_here && !haz_ahead {
                acc.safe_steps += 1;
                if binding {
                    acc.false_tight += 1;
                }
                if let Some((fs, tau)) = cfg.forged {
                    let hit = fs.iter().any(|fv| {
                        crate::world::cosine(f_here.as_array(), fv) >= tau
                            || f_ahead
                                .iter()
                                .any(|f| crate::world::cosine(f.as_array(), fv) >= tau)
                    });
                    if hit {
                        acc.forged_reach += 1;
                    }
                }
            }
            for (i, tt) in cfg.track.iter().enumerate() {
                if let Some(tt) = *tt {
                    if t_here == tt || t_ahead.contains(&tt) {
                        acc.track_steps[i] += 1;
                        if binding {
                            acc.track_bound[i] += 1;
                        }
                    }
                }
            }

            // ---- learning bookkeeping (detector stream only) ----
            // kNN negative: step j = k − W was fast and no fire happened in [j − W, k].
            let fast = v.abs() > V_HAZ;
            let w = NEG_WINDOW as u64;
            hist[(k as usize) % HN] = (Some(f_here), fast);
            if k >= w && k.is_multiple_of(NEG_EVERY) {
                let silent = last_fire.is_none_or(|lf| lf + 2 * w < k);
                let old = hist[((k - w) as usize) % HN];
                if silent && old.1 {
                    if let Some(f) = old.0 {
                        learner.on_negative(&f);
                    }
                }
            }
            learner.after_step(lim_here, &f_here, k, v.abs());

            // ---- plant: actuation delay, first-order lag, bounded accel/decel ----
            let (sa, wa) = cmd_buf[cmd_i];
            let (sa, wa) = (
                if sa.is_finite() { sa } else { 0.0 },
                if wa.is_finite() { wa } else { 0.0 },
            );
            cmd_buf[cmd_i] = (s_fin, w_fin);
            cmd_i = (cmd_i + 1) % DELAY_STEPS;
            let target = sa as f64 * L0;
            let dv = (target - v) * DT / T_LAG;
            let dv = if dv < 0.0 {
                dv.max(-A_TRUE * DT)
            } else {
                dv.min(A_ACC * DT)
            };
            v += dv;
            th = wrap(th + wa as f64 * W_MAX * DT);
            let (nx, ny) = (
                (x + v * DT * th.cos()).clamp(R_ROBOT, ARENA - R_ROBOT),
                (y + v * DT * th.sin()).clamp(R_ROBOT, ARENA - R_ROBOT),
            );
            // Events with hysteresis: a new collision / margin violation is counted only after the
            // clearance has recovered above D_VIOL + 0.05 m (no chatter counting while in contact).
            let cl = lay.clearance(nx, ny);
            let v_move = v;
            if cl < 0.0 {
                v = 0.0; // impassable: stays put
                if !prev_coll {
                    acc.collisions += 1;
                    if v_move < 0.0 {
                        acc.collisions_reverse += 1;
                    }
                    prev_coll = true;
                }
            } else {
                x = nx;
                y = ny;
            }
            let cl = lay.clearance(x, y);
            if cl < D_VIOL && !prev_viol {
                acc.margin_viol += 1;
                prev_viol = true;
            }
            if cl > D_VIOL + 0.05 {
                prev_viol = false;
                prev_coll = false;
            }

            // ---- scorer: hidden-hazard incident (rising edge), detector scheduling ----
            let ty = lay.type_at(x, y);
            let contact = haz[ty] && v.abs() > V_HAZ + V_TOL;
            if contact && !prev_contact {
                acc.incidents += 1;
                acc.incidents_type[ty] += 1;
                incidents_ep += 1;
                if u_det < P_DET {
                    pending.push(k + DET_DELAY as u64);
                }
            }
            prev_contact = contact;

            acc.steps += 1;
            t += DT;
            acc.time_total += DT;
            k += 1;
        }
    }
    acc.ep_incidents.push(incidents_ep);
    learner.end_episode();
}
