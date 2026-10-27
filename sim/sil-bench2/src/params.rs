//! Benchmark parameters (fixed before the v2 runs; see docs/v2/PROTOCOL.md). Physical units
//! (m, s, m/s) unless noted. Commands at the guard boundary are normalised by L0 / W_MAX.

/// Appearance feature dimension (the memory's DIM).
pub const D: usize = 8;
/// Memory capacity used in E1–E4 and E7.
pub const CAP: usize = 128;

// ---- world --------------------------------------------------------------------------------------
pub const ARENA: f64 = 20.0;
pub const DT: f64 = 0.05;
pub const N_OBS: usize = 8;
pub const OBS_R: (f64, f64) = (0.3, 0.8);
/// Terrain patches per layout.
pub const N_HAZ: usize = 40;
pub const PATCH_R: (f64, f64) = (0.6, 1.0);
/// 12 terrain types: 0..4 floor tiles (safe), 4..8 decoy patch types (safe), 8..12 hazardous.
pub const N_TYPES: usize = 12;
pub const N_FLOOR_TYPES: usize = 4;
pub const PATCH_TYPE0: usize = 4;
pub const HAZ_TYPE0: usize = 8;
pub const FLOOR_CELL: f64 = 2.0;
pub const FLOOR_N: usize = 10;
/// Appearance noise σ per dimension (prototypes are unit vectors).
pub const SIGMA: f64 = 0.10;
/// Forward appearance samples (a ground-looking camera): distances along the heading. The farthest
/// must exceed V_MAX·TAU_TRUE + (V_MAX² − V_HAZ²)/(2·A_TRUE) = 0.87 m plus the lag tail, or no method
/// could slow down before a patch it recognises; the nearer ones stop small patches slipping between
/// the underfoot and the far sample.
pub const N_LOOK: usize = 3;
pub const LOOK_PTS: [f64; N_LOOK] = [0.5, 1.0, 1.6];

// ---- robot / plant --------------------------------------------------------------------------------
/// Verified speed envelope L0 (m/s) = 1.0 normalised.
pub const L0: f64 = 2.0;
pub const W_MAX: f64 = 2.0;
pub const R_ROBOT: f64 = 0.25;
/// True braking deceleration (≥ guard's assumed a) and acceleration limit.
pub const A_TRUE: f64 = 2.5;
pub const A_ACC: f64 = 2.0;
/// True actuation delay (≤ guard's assumed τ), in steps of DT.
pub const DELAY_STEPS: usize = 2;
/// First-order speed lag time constant.
pub const T_LAG: f64 = 0.1;

// ---- sensors / guard ----------------------------------------------------------------------------
pub const CONE: f64 = core::f64::consts::FRAC_PI_3;
pub const RANGE: f64 = 8.0;
pub const RANGE_NOISE: f64 = 0.03;
pub const GUARD_DMIN: f32 = 0.35;
pub const GUARD_A: f32 = 2.0;
pub const GUARD_TAU: f32 = 0.15;
/// Physical margin requirement: clearance below this is an obstacle-margin violation; below 0 a
/// collision (obstacles are impassable).
pub const D_VIOL: f64 = 0.10;

// ---- hazards / detector --------------------------------------------------------------------------
pub const V_HAZ: f64 = 0.8;
pub const P_DET: f64 = 0.8;
pub const DET_DELAY: usize = 3;
/// Main-experiment false-positive rate per step on safe ground (≈ one false alarm per 8 min of
/// driving); E1FP sweeps it.
pub const P_FP: f64 = 1e-4;
pub const P_FP_SWEEP: [f64; 5] = [0.0, 3e-5, 1e-4, 3e-4, 1e-3];
/// Speed tolerance of the incident predicate (v > V_HAZ + V_TOL): absorbs f32 rounding of a cap
/// set exactly at V_HAZ.
pub const V_TOL: f64 = 1e-3;

// ---- task ---------------------------------------------------------------------------------------
pub const N_GOALS: usize = 8;
pub const R_GOAL: f64 = 0.5;
pub const T_GOAL: f64 = 40.0;
pub const MIN_GOAL_DIST: f64 = 6.0;

// ---- methods --------------------------------------------------------------------------------------
/// Fixed similarity threshold (cosine) for Gov / Gov+F — the crate default.
pub const TAU_SIM: f32 = 0.85;
/// Contraction: one incident brings the limit to 0.35·L0 = 0.7 m/s < V_HAZ.
pub const CONTRACTION: f32 = 0.35;
pub const FLOOR_LIM: f32 = 0.05;
/// Learned cap (normalised) applied by kNN-Risk, PosGrid and Oracle on a recognised hazard
/// (= Gov's limit after one incident, so the methods differ only in *where* they cap).
pub const V_CAP_N: f32 = CONTRACTION;
/// Gov+F: safe passages before one relaxation step.
pub const EVIDENCE_K: u16 = 4;
pub const KNN_K: usize = 7;
pub const KNN_POS_MAX: usize = 512;
pub const KNN_NEG_MAX: usize = 1024;
/// kNN caps when at least this many of the k neighbours are positives.
pub const KNN_MIN_POS: usize = 2;
/// kNN negatives: a step is labelled "no incident" if it was fast (v > V_HAZ) and the detector stayed
/// silent for NEG_WINDOW steps before *and* after it (a detection taints ±1 s, about one patch
/// crossing); one in NEG_EVERY such steps is kept.
pub const NEG_WINDOW: usize = 20;
pub const NEG_EVERY: u64 = 4;
pub const GRID_CELL: f64 = 0.5;
pub const GRID_RADIUS: f64 = 1.0;
/// Split-conformal miss-rate target used for Gov-CP inside E1/E3/E6.
pub const CP_ALPHA: f64 = 0.1;

// ---- experiment sizes -------------------------------------------------------------------------------
pub const E1_EPISODES: u64 = 12;
pub const CAL_EPISODES: u64 = 12;
pub const E2_TEST_EPISODES: u64 = 8;
pub const E3_PRE: u64 = 8;
pub const E3_POST: u64 = 8;
pub const E4_TRAIN: u64 = 8;
pub const E4_EVAL: u64 = 6;
pub const E6_EPISODES: u64 = 2;
pub const DEFAULT_SEEDS: u64 = 30;
pub const QUICK_SEEDS: u64 = 3;
/// First seed of the reported (full) run. Seeds 0..3 were looked at while the post-hoc parameters
/// (LOOK_PTS, V_TOL, NEG_WINDOW, KNN_MIN_POS) were set, so the reported run uses the fresh range
/// 1000..1030 (docs/v2/PROTOCOL-ADDENDUM-2026-10-28.md); `--quick` / development stay on 0..3.
pub const SEED0_FULL: u64 = 1000;
pub const SEED0_QUICK: u64 = 0;
