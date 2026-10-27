//! # contextual-guard — **Full** perception-driven adaptive safety (addresses: guard sees camera/memory)
//!
//! Binds **world-memory context** (visual/spatial) to the tighten-only envelope (`safety-memory`),
//! so the guard does not rely on IMU alone but on **full perception**: incidents are keyed on the
//! **perceptual context fingerprint**, and tightening occurs on **dynamic hazard (IMU) or contextual
//! hazard (proximity to a hazardous object/region in world memory)** — system-level protection.
//!
//! Preserves all Claim A properties (tighten-only, never exceeds the verified envelope).
//! `no_std`, seL4-ready.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use safety_memory::SafetyMemory;

/// Contextual hazard threshold (from world memory): proximity to a hazardous object/region.
pub const SPATIAL_RISK_THRESHOLD: f32 = 0.5;

/// Incident source (for logging/analysis).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IncidentSource {
    None,
    Dynamics, // dynamic hazard (IMU: filtered tilt/vibration/shock)
    Spatial,  // contextual hazard (world memory: proximity to hazardous object/region)
    Both,
}

/// Contextual guardian: adaptive safety envelope keyed on the **full perceptual context**.
pub struct ContextualGuardian<const CAP: usize, const DIM: usize> {
    safety: SafetyMemory<CAP, DIM>,
    hazard_prev: bool, // has the current hazard's onset been recorded? (rising-edge detection)
}

impl<const CAP: usize, const DIM: usize> ContextualGuardian<CAP, DIM> {
    pub const fn new(static_limit: f32) -> Self {
        Self {
            safety: SafetyMemory::new(static_limit),
            hazard_prev: false,
        }
    }

    pub fn with_params(mut self, sim_threshold: f32, contraction: f32, floor: f32) -> Self {
        self.safety = self.safety.with_params(sim_threshold, contraction, floor);
        self
    }

    pub fn incident_count(&self) -> usize {
        self.safety.incident_count()
    }

    /// Effective limit for the current perceptual context (≤ verified envelope always).
    pub fn effective_limit(&self, context: &[f32; DIM]) -> f32 {
        self.safety.effective_limit(context)
    }

    /// Full governance: keyed on the **perceptual context**, tightens on **dynamic or spatial hazard**.
    /// - `context`: current perception fingerprint (from world memory / encoder) — what the robot
    ///   "sees/senses".
    /// - `dynamics_danger`: filtered IMU hazard (tilt/vibration/shock).
    /// - `spatial_risk`: contextual hazard score [0,1] from a world-memory query (proximity to a
    ///   hazardous object/region). A NaN score counts as hazardous (fail-closed).
    ///
    /// **Rising edge only:** an incident is recorded on the cycle where the hazard *appears* (no
    /// hazard on the previous call), not on every cycle it persists. Previously sustained risk recorded
    /// one incident per cycle, flooring the limit within ~6 cycles and filling the memory within CAP
    /// cycles. Consequence (stated): a hazard that persists while the context changes is recorded once,
    /// at its onset context — the first *usable* context of the hazard: an onset on a NaN/±∞/all-zero
    /// context (which the memory cannot key on) stays pending until a usable context arrives. The
    /// returned source still reports the hazard on every cycle.
    /// Non-finite proposals are zeroed by the envelope (`SafetyMemory::govern`); a non-finite context
    /// gets the floor.
    pub fn govern(
        &mut self,
        context: &[f32; DIM],
        dynamics_danger: bool,
        spatial_risk: f32,
        proposed: &[f32],
        approved: &mut [f32],
    ) -> (f32, IncidentSource) {
        // 1) Project onto the effective envelope (key = perceptual context).
        let (lim, _mask) = self.safety.govern(context, proposed, approved);

        // 2) Detect incident from two sources (multi-modal).
        let spatial = spatial_risk.is_nan() || spatial_risk >= SPATIAL_RISK_THRESHOLD; // NaN ⇒ hazardous
        let src = match (dynamics_danger, spatial) {
            (true, true) => IncidentSource::Both,
            (true, false) => IncidentSource::Dynamics,
            (false, true) => IncidentSource::Spatial,
            (false, false) => IncidentSource::None,
        };

        // 3) Tighten (tighten-only) on the onset of any hazard — binds camera/memory to the guard.
        // The onset counts as consumed only once it has actually been recorded: on a cycle with an
        // unusable context (NaN/±∞/all-zero, ignored by the memory) it stays pending and is recorded
        // at the first usable context while the hazard lasts.
        let hazard = src != IncidentSource::None;
        self.hazard_prev = if hazard && !self.hazard_prev {
            self.safety.try_record_incident(context)
        } else {
            hazard
        };
        (lim, src)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(i: usize) -> [f32; 4] {
        let mut v = [0.1; 4];
        v[i % 4] = 1.0;
        v
    }

    #[test]
    fn spatial_context_alone_tightens() {
        // No IMU hazard — a hazardous visual context (near an edge) alone must tighten.
        let mut g = ContextualGuardian::<8, 4>::new(1.0);
        let mut app = [0.0; 1];
        let before = g.effective_limit(&ctx(1));
        let (_lim, src) = g.govern(&ctx(1), false, 0.9, &[0.95], &mut app);
        assert_eq!(src, IncidentSource::Spatial);
        assert!(
            g.effective_limit(&ctx(1)) < before,
            "visual context must tighten the guard"
        );
    }

    #[test]
    fn dynamics_danger_tightens_and_multimodal() {
        let mut g = ContextualGuardian::<8, 4>::new(1.0);
        let mut app = [0.0; 1];
        let (_l, src) = g.govern(&ctx(2), true, 0.9, &[0.5], &mut app);
        assert_eq!(src, IncidentSource::Both); // IMU + context together
    }

    // Regression (audit contextual-guard-per-cycle-compounding): sustained risk used to record an
    // incident every cycle (limit floored in 6 cycles, CAP=8 filled in 8). Now: one per onset.
    #[test]
    fn sustained_risk_records_one_incident_per_onset() {
        let mut g = ContextualGuardian::<8, 4>::new(1.0);
        let mut app = [0.0; 1];
        for _ in 0..20 {
            let (_l, src) = g.govern(&ctx(1), false, 0.9, &[0.5], &mut app);
            assert_eq!(src, IncidentSource::Spatial);
        }
        assert_eq!(g.incident_count(), 1, "one incident per hazard onset");
        assert!((g.effective_limit(&ctx(1)) - 0.6).abs() < 1e-6);
        // hazard clears, then reappears ⇒ a second incident
        g.govern(&ctx(1), false, 0.0, &[0.5], &mut app);
        g.govern(&ctx(1), true, 0.0, &[0.5], &mut app);
        g.govern(&ctx(1), true, 0.0, &[0.5], &mut app);
        assert_eq!(g.incident_count(), 2);
    }

    // Regression (review: rising-edge fail-open): a hazard whose onset fell on a cycle with an
    // unusable context (NaN / ±∞ / all-zero, which `record_incident` ignores) still consumed the
    // onset, so once the context was valid again nothing was ever recorded while the hazard lasted
    // (incident_count 0, limit stayed at L0). Now the onset stays pending until it is recorded.
    #[test]
    fn onset_on_unusable_context_is_recorded_when_context_returns() {
        for bad in [[f32::NAN; 4], [0.0; 4], [f32::INFINITY, 0.0, 0.0, 1.0]] {
            let mut g = ContextualGuardian::<8, 4>::new(1.0);
            let mut app = [0.0; 1];
            let (lim, _) = g.govern(&bad, true, 0.0, &[0.5], &mut app);
            assert_eq!(lim, 0.05); // the unusable context itself gets the floor
            for _ in 0..5 {
                g.govern(&ctx(1), true, 0.0, &[0.5], &mut app);
            }
            assert_eq!(g.incident_count(), 1, "onset lost after {bad:?}");
            assert!((g.effective_limit(&ctx(1)) - 0.6).abs() < 1e-6);
        }
    }

    // Fail-closed inputs: NaN risk counts as a hazard; NaN context gets the floor; NaN command → 0.
    #[test]
    fn non_finite_inputs_fail_closed() {
        let mut g = ContextualGuardian::<8, 4>::new(1.0);
        let mut app = [9.0; 2];
        let (_l, src) = g.govern(&ctx(2), false, f32::NAN, &[0.1, 0.1], &mut app);
        assert_eq!(src, IncidentSource::Spatial);
        let (lim, _src) = g.govern(&[f32::NAN; 4], false, 0.0, &[f32::NAN, 0.9], &mut app);
        assert_eq!(lim, 0.05);
        assert_eq!(app, [0.0, 0.05]);
    }

    #[test]
    fn safe_context_untouched_and_within_envelope() {
        let mut g = ContextualGuardian::<8, 4>::new(1.0);
        let mut app = [0.0; 1];
        let (lim, src) = g.govern(&ctx(0), false, 0.1, &[0.4], &mut app);
        assert_eq!(src, IncidentSource::None);
        assert!((lim - 1.0).abs() < 1e-6); // full envelope, no violation
        assert!((app[0] - 0.4).abs() < 1e-6);
    }
}

// ===== proptest properties =====
#[cfg(test)]
mod proptests {
    use super::*;
    use proptest::prelude::*;

    fn risk() -> impl Strategy<Value = f32> {
        prop_oneof![
            4 => 0.0f32..1.0,
            1 => Just(f32::NAN),
            1 => Just(f32::INFINITY),
            1 => Just(f32::NEG_INFINITY),
        ]
    }

    /// Context `c`: 0..4 = one of four usable fingerprints, 4.. = unusable or extreme (NaN, all-zero,
    /// ±∞ component, huge finite components).
    fn context(c: usize) -> [f32; 4] {
        match c {
            0..=3 => {
                let mut v = [0.1f32; 4];
                v[c] = 1.0;
                v
            }
            4 => [f32::NAN; 4],
            5 => [0.0; 4],
            6 => [f32::INFINITY, 0.1, f32::NEG_INFINITY, 1.0],
            _ => [f32::MAX, 0.1, 0.1, -f32::MAX], // huge but finite: usable
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4096))]

        /// Incidents are recorded once per hazard onset (rising edge, at the first usable context of
        /// the hazard), never more; the limit stays within [floor, L0] and every approved command
        /// within ±limit, for any risk/danger/context stream (NaN/±∞ risk, NaN/±∞/all-zero/huge
        /// contexts included).
        #[test]
        fn one_incident_per_onset_and_contained(
            stream in prop::collection::vec((any::<bool>(), risk(), 0usize..8, -3.0f32..3.0), 1..60),
        ) {
            let mut g = ContextualGuardian::<64, 4>::new(1.0);
            let mut prev = false;
            let mut onsets = 0usize;
            for (danger, r, c, p) in &stream {
                let ctx = context(*c);
                let usable = ctx.iter().all(|x| x.is_finite()) && ctx.iter().any(|x| *x != 0.0);
                let mut app = [0.0f32; 1];
                let (lim, src) = g.govern(&ctx, *danger, *r, &[*p], &mut app);
                let hazard = *danger || r.is_nan() || *r >= SPATIAL_RISK_THRESHOLD;
                prop_assert_eq!(src != IncidentSource::None, hazard);
                // oracle: an onset is recorded at the first usable context of the hazard
                if hazard && !prev {
                    if usable {
                        onsets += 1;
                    }
                    prev = usable;
                } else {
                    prev = hazard;
                }
                prop_assert!((0.05..=1.0).contains(&lim));
                prop_assert!(app[0].abs() <= lim);
            }
            prop_assert_eq!(g.incident_count(), onsets);
        }
    }
}
