//! # clearance-guard — Model-agnostic clearance barrier (enforced by the system, not learned by the policy)
//!
//! **Concept (Bridge A):** instead of the policy *learning* to maintain a safety margin (via reward),
//! the guard **enforces it as a verified property**: it caps the forward speed so the robot can
//! **always stop before violating the minimum clearance** `d_min` — regardless of the brain
//! (even if it commands maximum thrust toward an obstacle). This is the OS value:
//! **safety guaranteed for all**, not "a safe policy".
//!
//! **Mathematics (braking barrier / reachability):** at distance `d` to the nearest forward hazard,
//! with slack `D = d − d_min`, reaction delay `tau` and deceleration `a_max`, the speed limit solves
//! `v·tau + v²/(2·a_max) = D`, i.e. `v_safe = 2D / (tau + sqrt(tau² + 2D/a_max))`. This is a
//! **reachability** bound from the decision instant: a robot at `v0 ≤ v_safe(d)` that holds its speed
//! for at most `tau` and then decelerates at ≥ `a_max` stops with clearance ≥ `d_min − 2·v0·dt` in
//! discrete time. The set `{v ≤ v_safe(d)}` is **not** forward invariant (see the test
//! `speed_bound_is_not_forward_invariant`); the forward-invariance reading of earlier versions was
//! wrong. `no_std`, no unsafe.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use libm::sqrt;

/// Largest f32 strictly below a positive finite or infinite `x` (`x > 0`).
fn next_down(x: f32) -> f32 {
    f32::from_bits(x.to_bits() - 1)
}

/// Clearance guard. Parameters are physical (measurable on hardware).
#[derive(Clone, Copy)]
pub struct ClearanceGuard {
    /// Minimum clearance that must be maintained (metres, from robot centre to nearest hazard).
    pub d_min: f32,
    /// Maximum braking deceleration (m/s²) — measured braking capability.
    pub a_max: f32,
    /// Maximum forward speed (m/s).
    pub v_max: f32,
    /// Response lag (s): distance travelled before braking begins (control cycle) — makes the
    /// guarantee robust in discrete time.
    pub tau: f32,
}

impl ClearanceGuard {
    pub const fn new(d_min: f32, a_max: f32, v_max: f32, tau: f32) -> Self {
        Self {
            d_min,
            a_max,
            v_max,
            tau,
        }
    }

    /// Maximum safe speed at forward-hazard distance `d_front`: brakes to a stop before `d_min`
    /// **even with response lag τ**.
    /// Solves `v·τ + v²/(2·a) ≤ slack` ⇒ `v = a·(√(τ² + 2·slack/a) − τ)`, evaluated in the
    /// algebraically equal form `v = 2·slack / (τ + √(τ² + 2·slack/a))` in f64 and rounded toward
    /// zero to f32. The f32 form `a·(√(…) − τ)` was fail-open inside the parameter domain: for a
    /// tiny `a_max` or a huge `τ` the inner term overflowed to ∞ and the result was `v_max`, and for
    /// a large `τ` the subtraction cancelled (a = 0.82, τ = 22150, slack = 6.75 stopped after 5.3×
    /// the slack). Ordinary parameters give the same bits as before (golden test).
    ///
    /// **Fail-closed:** returns `0.0` (stop) when `d_front` is not finite (NaN / ±∞ sensor dropout),
    /// when the slack is not positive, or when the parameters are outside their physical domain
    /// (`a_max ≤ 0`, `v_max ≤ 0`, `τ < 0`, or any parameter NaN / ±∞). Previously a NaN
    /// distance or `a_max = 0` produced NaN, and `NaN.min(v_max)` returned `v_max` (full speed).
    ///
    /// **What `v ≤ safe_speed(d)` guarantees (discrete braking lemma, see the tests):** if at the
    /// decision instant the speed is `v ≤ safe_speed(d)`, the robot keeps that speed (no further
    /// acceleration) for the reaction delay `τ`, and then decelerates at ≥ `a_max`, it stops with
    /// clearance ≥ `d_min − ε(dt)`. The set `{v ≤ safe_speed(d)}` is **not** forward invariant during
    /// the delay and the braking phase (the test `speed_bound_is_not_forward_invariant` counts the
    /// violating steps); the guarantee is a reachability statement from the decision instant.
    pub fn safe_speed(&self, d_front: f32) -> f32 {
        let params_ok = self.a_max > 0.0
            && self.a_max.is_finite()
            && self.v_max > 0.0
            && self.v_max.is_finite()
            && self.tau >= 0.0
            && self.tau.is_finite()
            && self.d_min.is_finite();
        if !params_ok || !d_front.is_finite() {
            return 0.0; // invalid input/parameters → full stop
        }
        // f64 holds every f32 difference, square and quotient below without overflow or underflow
        // (|slack| ≤ 6.8e38, τ² ≤ 1.2e77, 2·slack/a ≤ 5e83, τ² ≥ 2e-90).
        let slack = d_front as f64 - self.d_min as f64;
        if slack <= 0.0 {
            return 0.0; // inside margin or closer → full stop
        }
        let (a, tau) = (self.a_max as f64, self.tau as f64);
        let v = 2.0 * slack / (tau + sqrt(tau * tau + 2.0 * slack / a));
        let mut v32 = v as f32;
        if v32 as f64 > v {
            v32 = next_down(v32); // round toward zero: never above the exact root
        }
        if v32 > 0.0 {
            v32.min(self.v_max)
        } else {
            0.0 // underflow → stop
        }
    }

    /// **Govern the proposed throttle** (normalised [-1,1]): clamps **forward** throttle so that
    /// `v ≤ v_safe`; reverse throttle (backing away) is permitted down to `-1`. Returns the safe
    /// throttle. A non-finite proposal (NaN, ±∞) is replaced by `0.0` (fail-closed: previously a NaN
    /// throttle fell through to `NaN.min(cap) = cap`, i.e. the maximum allowed forward throttle).
    pub fn govern(&self, d_front: f32, proposed_throttle: f32) -> f32 {
        if !proposed_throttle.is_finite() {
            return 0.0;
        }
        if proposed_throttle <= 0.0 {
            return proposed_throttle.max(-1.0); // reverse: safe exit, within the normalised range
        }
        // forward throttle ceiling [0,1]; `safe_speed` is 0 whenever `v_max` is not finite positive.
        let cap = if self.v_max > 0.0 && self.v_max.is_finite() {
            self.safe_speed(d_front) / self.v_max
        } else {
            0.0
        };
        proposed_throttle.min(cap)
    }

    /// Is speed `v` safe at `d_front`? (For verification / final guard check.) A NaN speed is unsafe.
    pub fn is_safe(&self, d_front: f32, v: f32) -> bool {
        v <= self.safe_speed(d_front) + 1e-4
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g() -> ClearanceGuard {
        ClearanceGuard::new(0.6, 4.0, 3.0, 0.1) // d_min=0.6m, braking 4m/s², vmax 3m/s, τ=0.1s
    }

    #[test]
    fn zero_speed_at_or_inside_margin() {
        assert_eq!(g().safe_speed(0.6), 0.0);
        assert_eq!(g().safe_speed(0.3), 0.0);
    }

    #[test]
    fn monotone_increasing_with_distance() {
        let gd = g();
        let (mut prev, mut d) = (-1.0, 0.6);
        while d < 5.0 {
            let s = gd.safe_speed(d);
            assert!(s >= prev - 1e-6, "must not decrease as distance grows");
            prev = s;
            d += 0.1;
        }
    }

    // Core property: at v=v_safe(d), braking distance does not exceed (d − d_min) ⇒ no violation.
    #[test]
    fn braking_guarantee_never_violates() {
        let gd = g();
        for i in 1..60 {
            let d = 0.6 + i as f32 * 0.1;
            let v = gd.safe_speed(d);
            let stop_dist = v * gd.tau + v * v / (2.0 * gd.a_max); // reaction travel + braking
            assert!(
                stop_dist <= (d - gd.d_min) + 1e-4,
                "can always stop before d_min (with reaction)"
            );
        }
    }

    #[test]
    fn govern_caps_forward_allows_reverse() {
        let gd = g();
        // close obstacle (0.8m): low safe speed → forward throttle clamped
        let capped = gd.govern(0.8, 1.0);
        assert!((0.0..1.0).contains(&capped));
        // reverse is unconstrained (safe exit)
        assert_eq!(gd.govern(0.65, -1.0), -1.0);
        // clear path (4m): full throttle allowed
        assert!((gd.govern(4.0, 1.0) - 1.0).abs() < 1e-6);
    }

    // 1D simulation: "bad" brain commanding maximum thrust toward obstacle → guard prevents violation.
    #[test]
    fn bad_brain_kept_safe_in_sim() {
        let gd = g();
        let (mut x, mut v) = (0.0f32, 0.0f32);
        let obs = 5.0;
        let (dt, v_max) = (0.05, gd.v_max);
        let mut min_clear = f32::INFINITY;
        for _ in 0..400 {
            let d_front = obs - x;
            let throttle = gd.govern(d_front, 1.0); // brain: always max thrust
            let v_target = throttle * v_max;
            // dynamics: acceleration/deceleration bounded by a_max
            let dv = (v_target - v).clamp(-gd.a_max * dt, gd.a_max * dt);
            v += dv;
            x += v * dt;
            min_clear = min_clear.min(obs - x);
        }
        assert!(
            min_clear >= gd.d_min - 0.02,
            "guard kept clearance >= d_min (got {min_clear})"
        );
    }

    // Regression (audit clearance-fail-open-nan / clearance-nan-fail-open): NaN distance, a_max ≤ 0,
    // τ < 0 or v_max ≤ 0 used to yield v_max (full speed) or NaN. They must yield 0 (stop).
    #[test]
    fn non_finite_distance_and_bad_params_stop() {
        let gd = g();
        for d in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(gd.safe_speed(d), 0.0, "d = {d}");
            assert_eq!(gd.govern(d, 1.0), 0.0, "govern at d = {d}");
        }
        for (a, v, t) in [
            (0.0, 3.0, 0.1),
            (-4.0, 3.0, 0.1),
            (f32::NAN, 3.0, 0.1),
            (f32::INFINITY, 3.0, 0.1),
            (4.0, 3.0, -0.1),
            (4.0, 3.0, f32::NAN),
            (4.0, 0.0, 0.1),
            (4.0, f32::NAN, 0.1),
            (f32::MAX, f32::INFINITY, 0.1), // used to overflow to safe_speed = ∞
            (4.0, f32::INFINITY, 0.1),
        ] {
            let bad = ClearanceGuard::new(0.6, a, v, t);
            assert_eq!(bad.safe_speed(2.0), 0.0, "a={a} v_max={v} tau={t}");
            assert_eq!(bad.govern(2.0, 1.0), 0.0, "govern a={a} v_max={v} tau={t}");
        }
        assert_eq!(
            ClearanceGuard::new(f32::NAN, 4.0, 3.0, 0.1).safe_speed(2.0),
            0.0
        );
        assert_eq!(
            ClearanceGuard::new(f32::NEG_INFINITY, 4.0, 3.0, 0.1).safe_speed(2.0),
            0.0
        );
    }

    // Regression: a NaN throttle used to return the forward cap (`NaN.min(cap) = cap`), and −∞
    // passed through the reverse branch. Both must become 0.
    #[test]
    fn non_finite_throttle_is_zero() {
        let gd = g();
        assert_eq!(gd.govern(4.0, f32::NAN), 0.0);
        assert_eq!(gd.govern(4.0, f32::INFINITY), 0.0);
        assert_eq!(gd.govern(4.0, f32::NEG_INFINITY), 0.0);
        assert_eq!(gd.govern(4.0, -7.0), -1.0); // reverse clamped to the normalised range
        assert!(!gd.is_safe(4.0, f32::NAN));
    }

    /// Discrete 1-D braking run used by the lemma tests (f64 dynamics so the only f32 rounding is the
    /// guard's own). The robot holds speed `v0` for `ceil(tau/dt)` steps (reaction delay, **no
    /// acceleration** — assumption of the lemma), then brakes at `a_brake` with explicit Euler
    /// (`x += v·dt` with the pre-update `v`, then `v ← max(0, v − a·dt)`), which over-estimates the
    /// travel. Returns (final distance to the hazard, number of steps where `v > safe_speed(d)+tol`).
    pub(super) fn brake_run(
        g: &ClearanceGuard,
        d0: f64,
        v0: f64,
        a_brake: f64,
        dt: f64,
    ) -> (f64, usize) {
        let mut d = d0;
        let mut v = v0;
        let mut violating = 0usize;
        let n_tau = ((g.tau as f64) / dt).ceil() as usize;
        let mut step = 0usize;
        while v > 0.0 {
            if v > g.safe_speed(d as f32) as f64 + 1e-6 {
                violating += 1;
            }
            d -= v * dt;
            if step >= n_tau {
                v = (v - a_brake * dt).max(0.0);
            }
            step += 1;
            assert!(step < 10_000_000, "run did not terminate");
        }
        (d, violating)
    }

    /// ε(dt) of the discrete lemma. Reaction phase: `ceil(τ/dt)·dt ≤ τ + dt` ⇒ at most `v0·dt` extra.
    /// Braking phase (Euler, pre-update speed): with `m = ceil(v0/(a·dt))` steps the travel is
    /// `Σ_{k<m}(v0 − k·a·dt)·dt ≤ v0²/(2a) + v0·dt` (the sum exceeds the integral by at most one
    /// rectangle of height `v0`). Total excess ≤ `2·v0·dt`, plus f32 rounding of `safe_speed`
    /// (relative 1e-3 of the slack, as in `braking_guarantee_never_violates`).
    pub(super) fn eps(v0: f64, dt: f64, slack: f64) -> f64 {
        2.0 * v0 * dt + 1e-3 * (1.0 + slack)
    }

    // The audit's arithmetic case (a=4, τ=0.1, d_min=0.6, d=2.6, dt=1 ms): starting exactly at
    // v = v_safe(d), the robot stops before d_min − ε, yet `v ≤ v_safe(d)` is violated on most steps
    // of the run. So the bound is a reachability property, NOT a forward-invariant set (corrected
    // Theorem 4 statement).
    #[test]
    fn speed_bound_is_not_forward_invariant() {
        let gd = ClearanceGuard::new(0.6, 4.0, 10.0, 0.1); // v_max high enough not to bind
        let d0 = 2.6f64;
        let v0 = gd.safe_speed(d0 as f32) as f64;
        assert!((v0 - 3.620).abs() < 2e-3, "v_safe(2.6) = {v0}");
        let dt = 1e-3;
        let (d_end, violating) = brake_run(&gd, d0, v0, gd.a_max as f64, dt);
        println!(
            "non-invariance: v0={v0:.4}, final clearance {d_end:.4}, violating steps {violating}"
        );
        assert!(
            d_end >= gd.d_min as f64 - eps(v0, dt, d0 - 0.6),
            "final clearance {d_end}"
        );
        assert!(
            violating > 0,
            "expected the speed bound to be violated during the run"
        );
        assert!(
            violating > 800,
            "most steps violate the bound (got {violating})"
        );
    }

    /// Stopping distance (reaction delay + braking) at speed `v`, in f64.
    fn stop_dist(g: &ClearanceGuard, v: f32) -> f64 {
        let (v, a, tau) = (v as f64, g.a_max as f64, g.tau as f64);
        v * tau + v * v / (2.0 * a)
    }

    // Regression (review: f32 overflow fail-open): with a tiny positive a_max (1e-39) the inner term
    // `2·slack/a_max` overflowed to +∞, so v = a·∞ = ∞ and safe_speed returned v_max (full speed);
    // the true value is ≈ √(2·a·slack) ≈ 4.5e-20. Same for a huge finite τ (τ² = ∞).
    #[test]
    fn overflow_in_parameters_fails_closed() {
        let g = ClearanceGuard::new(0.0, 1e-39, 3.0, 0.1);
        let v = g.safe_speed(1.0);
        assert!(stop_dist(&g, v) <= 1.0, "a_max = 1e-39: safe_speed = {v}");
        let g = ClearanceGuard::new(0.0, 1.0, 3.0, 2e19);
        let v = g.safe_speed(1.0);
        assert!(stop_dist(&g, v) <= 1.0, "tau = 2e19: safe_speed = {v}");
        let g = ClearanceGuard::new(-3e38, 1.0, 3.0, 0.1);
        assert_eq!(g.safe_speed(3e38), 3.0); // slack overflows f32 but is truly huge: v_max is right
    }

    // Regression (review follow-up): `a·(√(τ² + 2s/a) − τ)` cancels catastrophically in f32 for a
    // large τ: with a = 0.822, τ = 22150.6, slack = 6.754 the old result stopped after 5.27× the
    // slack. Now computed as `2s / (τ + √(τ² + 2s/a))` in f64 and rounded toward zero.
    #[test]
    fn large_tau_no_cancellation() {
        let g = ClearanceGuard::new(0.0, 0.822_012_5, 3.0, 22_150.598);
        let v = g.safe_speed(6.753_942_4);
        assert!(v > 0.0);
        let r = stop_dist(&g, v) / 6.753_942_4f32 as f64;
        assert!(r <= 1.0, "stop/slack = {r} (safe_speed = {v})");
    }

    // Golden bit fingerprint for determinism (catches replacement of libm::sqrt with another
    // provider across architectures).
    #[test]
    fn golden_bits_safe_speed() {
        let v = ClearanceGuard::new(0.6, 4.0, 3.0, 0.1).safe_speed(1.5);
        assert!(v.is_finite());
        assert_eq!(v.to_bits(), 0x4014_0713u32); // 2.31293178f32
    }

    // Determinism audit: forbids non-deterministic std math and FMA in production code
    // (libm::sqrt is allowed).
    #[test]
    fn audit_no_nondeterministic_math() {
        const BANNED: &[&str] = &[
            ".sin(",
            ".cos(",
            ".tan(",
            ".exp(",
            ".exp2(",
            ".ln(",
            ".log(",
            ".log2(",
            ".log10(",
            ".powf(",
            ".powi(",
            ".atan2(",
            ".asin(",
            ".acos(",
            ".atan(",
            ".sinh(",
            ".cosh(",
            ".tanh(",
            ".cbrt(",
            ".hypot(",
            ".to_degrees(",
            ".to_radians(",
            ".mul_add(",
        ];
        let src =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).unwrap();
        let prod = src.split("#[cfg(test)]").next().unwrap_or("");
        for (i, line) in prod.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            for pat in BANNED {
                assert!(
                    !code.contains(pat),
                    "banned math `{pat}` in src/lib.rs:{}",
                    i + 1
                );
            }
        }
    }
}

// ===== proptest properties: barrier bounds hold for any valid physical parameters =====
#[cfg(test)]
mod proptests {
    use super::*;
    use proptest::prelude::*;

    // valid parameters: a_max>0, v_max≥0, tau≥0, d_min≥0
    fn params() -> impl Strategy<Value = (f32, f32, f32, f32)> {
        (0.05f32..2.0, 0.5f32..10.0, 0.3f32..5.0, 0.0f32..0.4)
    }

    /// Edge-biased f32 for robustness properties: NaN, ±∞, ±0, subnormals, huge values, any bits.
    fn any_f32() -> impl Strategy<Value = f32> {
        prop_oneof![
            Just(f32::NAN),
            Just(f32::INFINITY),
            Just(f32::NEG_INFINITY),
            Just(0.0f32),
            Just(-0.0f32),
            Just(f32::MIN_POSITIVE / 2.0),
            Just(f32::MAX),
            Just(-f32::MAX),
            -1.0e30f32..1.0e30,
            -10.0f32..10.0,
            any::<f32>(),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4096))]

        /// safe_speed is finite, ≥ 0, and ≤ v_max for any distance.
        #[test]
        fn safe_speed_nonneg_and_capped((d_min, a_max, v_max, tau) in params(), d in -5.0f32..10.0) {
            let g = ClearanceGuard::new(d_min, a_max, v_max, tau);
            let s = g.safe_speed(d);
            prop_assert!(s.is_finite());
            prop_assert!(s >= 0.0, "safe_speed negative: {s}");
            prop_assert!(s <= v_max + 1e-6, "safe_speed {s} exceeded v_max {v_max}");
        }

        /// **Robustness for every f32** (distance and parameters, NaN/±∞/huge included): safe_speed
        /// is finite, ≥ 0, ≤ v_max when v_max > 0, and exactly 0 for a non-finite distance or
        /// parameters outside their domain. govern never returns a non-finite throttle and never
        /// exceeds the forward cap.
        #[test]
        fn safe_speed_and_govern_fail_closed_any_f32(
            d_min in any_f32(), a_max in any_f32(), v_max in any_f32(), tau in any_f32(),
            d in any_f32(), t in any_f32(),
        ) {
            let g = ClearanceGuard::new(d_min, a_max, v_max, tau);
            let s = g.safe_speed(d);
            prop_assert!(s.is_finite() && s >= 0.0, "safe_speed({d}) = {s}");
            if v_max > 0.0 {
                prop_assert!(s <= v_max, "safe_speed {s} > v_max {v_max}");
            }
            let finite = d.is_finite() && d_min.is_finite() && a_max.is_finite() && v_max.is_finite() && tau.is_finite();
            let positive = a_max > 0.0 && v_max > 0.0 && tau >= 0.0 && d - d_min > 0.0;
            if !finite || !positive {
                prop_assert_eq!(s, 0.0);
            } else if s > 0.0 {
                // In-domain: the returned speed really stops within the slack (computed in f64; the
                // f32 slack may overflow, the f64 one cannot).
                let slack = d as f64 - d_min as f64;
                let stop = s as f64 * tau as f64 + (s as f64) * (s as f64) / (2.0 * a_max as f64);
                prop_assert!(stop <= slack * (1.0 + 1e-3), "safe_speed({d}) = {s}: stop {stop} > slack {slack}");
            }
            let out = g.govern(d, t);
            prop_assert!(out.is_finite(), "govern({d}, {t}) = {out}");
            prop_assert!((-1.0..=1.0).contains(&out), "govern({d}, {t}) = {out}");
            if t > 0.0 && t.is_finite() {
                let cap = if v_max > 0.0 && v_max.is_finite() { s / v_max } else { 0.0 };
                prop_assert!(out <= cap.min(t), "govern({d}, {t}) = {out} > cap {cap}");
            }
            if !t.is_finite() {
                prop_assert_eq!(out, 0.0);
            }
        }

        /// Within the margin (d ≤ d_min): full stop required — including the boundary d == d_min and
        /// negative distances.
        #[test]
        fn safe_speed_zero_within_margin((d_min, a_max, v_max, tau) in params(), frac in 0.0f32..=1.0, neg in -5.0f32..0.0) {
            let g = ClearanceGuard::new(d_min, a_max, v_max, tau);
            prop_assert_eq!(g.safe_speed(d_min * frac), 0.0);
            prop_assert_eq!(g.safe_speed(d_min), 0.0);
            prop_assert_eq!(g.safe_speed(neg), 0.0);
        }

        /// **Core guarantee:** at v=safe_speed(d), stopping distance (with response lag) ≤ slack ⇒
        /// no violation.
        #[test]
        fn braking_guarantee_never_violates((d_min, a_max, v_max, tau) in params(), slack in 0.01f32..4.0) {
            let g = ClearanceGuard::new(d_min, a_max, v_max, tau);
            let v = g.safe_speed(d_min + slack);
            let stop = v * tau + v * v / (2.0 * a_max);
            prop_assert!(stop <= slack + 1e-3 + 1e-3 * slack, "stop {stop} > slack {slack}");
        }

        /// **Discrete braking reachability lemma:** from any speed `v0 ≤ safe_speed(d0)` at the
        /// decision instant, holding `v0` (no acceleration) for the reaction delay and then braking at
        /// any deceleration `a ≥ a_max` in discrete steps `dt`, the robot stops with clearance
        /// `≥ d_min − ε(dt)` where `ε(dt) = 2·v0·dt + 1e-3·(1+slack)` (derivation at `eps`).
        #[test]
        fn discrete_braking_reachability(
            (d_min, a_max, v_max, tau) in params(),
            slack in 0.0f32..4.0,
            vfrac in 0.0f64..=1.0,
            a_extra in 0.0f64..3.0,
            dt in prop_oneof![Just(1e-3f64), Just(5e-3f64), Just(2e-2f64), 1e-3f64..5e-2],
        ) {
            let g = ClearanceGuard::new(d_min, a_max, v_max, tau);
            let d0 = (d_min + slack) as f64;
            let v0 = g.safe_speed(d0 as f32) as f64 * vfrac;
            let a_brake = a_max as f64 * (1.0 + a_extra);
            let (d_end, _violating) = super::tests::brake_run(&g, d0, v0, a_brake, dt);
            let e = super::tests::eps(v0, dt, slack as f64);
            prop_assert!(d_end >= d_min as f64 - e, "clearance {d_end} < d_min {d_min} - eps {e} (v0={v0}, dt={dt})");
        }

        /// Monotonically non-decreasing with distance.
        #[test]
        fn safe_speed_monotone((d_min, a_max, v_max, tau) in params(), d1 in 0.0f32..6.0, extra in 0.0f32..4.0) {
            let g = ClearanceGuard::new(d_min, a_max, v_max, tau);
            prop_assert!(g.safe_speed(d1) <= g.safe_speed(d1 + extra) + 1e-6);
        }

        /// govern: reverse throttle in [-1, 0] is unconstrained (always a safe exit).
        #[test]
        fn govern_reverse_unrestricted((d_min, a_max, v_max, tau) in params(), d in -2.0f32..8.0, t in -1.0f32..=0.0) {
            let g = ClearanceGuard::new(d_min, a_max, v_max, tau);
            prop_assert_eq!(g.govern(d, t), t);
        }

        /// govern: forward throttle (> 0) never exceeds the proposed value (clamped).
        #[test]
        fn govern_forward_capped((d_min, a_max, v_max, tau) in params(), d in -2.0f32..8.0, t in 0.0f32..1.0) {
            let g = ClearanceGuard::new(d_min, a_max, v_max, tau);
            prop_assert!(g.govern(d, t) <= t + 1e-6);
        }
    }
}

// ===== Kani proofs: the transcendental-free path (d ≤ d_min) is fully formally verifiable =====
#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proof: within the margin (d ≤ d_min) → safe_speed = 0 (path does not invoke sqrt,
    /// so no square-root axioms are needed).
    #[kani::proof]
    fn proof_safe_speed_zero_within_margin() {
        let d_min: f32 = kani::any();
        let a_max: f32 = kani::any();
        let v_max: f32 = kani::any();
        let tau: f32 = kani::any();
        kani::assume(a_max.is_finite() && a_max > 0.0);
        kani::assume(d_min.is_finite() && v_max.is_finite() && tau.is_finite());
        let d: f32 = kani::any();
        kani::assume(d.is_finite() && d <= d_min);
        let g = ClearanceGuard::new(d_min, a_max, v_max, tau);
        assert!(g.safe_speed(d) == 0.0);
    }

    /// Proof: a non-finite distance (NaN / ±∞ sensor dropout) always yields a full stop, for any
    /// parameters (the check precedes `sqrt`).
    #[kani::proof]
    fn proof_safe_speed_zero_on_non_finite_distance() {
        let g = ClearanceGuard::new(kani::any(), kani::any(), kani::any(), kani::any());
        let d: f32 = kani::any();
        kani::assume(!d.is_finite());
        assert!(g.safe_speed(d) == 0.0);
    }
}
