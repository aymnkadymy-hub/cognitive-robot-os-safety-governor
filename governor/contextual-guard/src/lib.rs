//! # contextual-guard — Multi-modal & Reflex-Arc Adaptive Safety Compositors
//!
//! Provides two `no_std`, `#![forbid(unsafe_code)]`, allocation-free safety compositors:
//! 1. `ContextualGuardian`: binds visual/spatial `world-memory` risk + IMU dynamics into `SafetyMemory`.
//! 2. `ReflexGovernor`: the pure, host-testable core executed inside `sel4-guard-pd` on the seL4
//!    microkernel, composing Watchdog + `SafetyMemory` (Claim A) + `SafetyModel` +
//!    `MahalanobisOod` + `ClearanceGuard` over the typed 3-region `governor-abi` frames.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use clearance_guard::ClearanceGuard;
use governor_abi::{
    enforce_limit_with_bound, heartbeat_stalled, ApprovalFrame, ProposalFrame, SensorFrame,
    HARD_LIMIT,
};
use ood_detector::MahalanobisOod;
use safety_memory::SafetyMemory;
use safety_model::SafetyModel;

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
}

impl<const CAP: usize, const DIM: usize> ContextualGuardian<CAP, DIM> {
    pub const fn new(static_limit: f32) -> Self {
        Self {
            safety: SafetyMemory::new(static_limit),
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
    pub fn govern(
        &mut self,
        context: &[f32; DIM],
        dynamics_danger: bool,
        spatial_risk: f32,
        proposed: &[f32],
        approved: &mut [f32],
    ) -> (f32, IncidentSource) {
        let (lim, _mask) = self.safety.govern(context, proposed, approved);

        let spatial = spatial_risk >= SPATIAL_RISK_THRESHOLD;
        let src = match (dynamics_danger, spatial) {
            (true, true) => IncidentSource::Both,
            (true, false) => IncidentSource::Dynamics,
            (false, true) => IncidentSource::Spatial,
            (false, false) => IncidentSource::None,
        };

        if src != IncidentSource::None {
            self.safety.record_incident(context);
        }
        (lim, src)
    }
}

/// Pure, host-testable seL4 reflex-arc safety governor composing:
/// Watchdog + `SafetyMemory` (Claim A) + `SafetyModel` + `MahalanobisOod` + `ClearanceGuard`.
pub struct ReflexGovernor<const CAP: usize = 32> {
    last_heartbeat: u64,
    pub memory: SafetyMemory<CAP, 3>,
    pub model: SafetyModel<3>,
    pub ood: MahalanobisOod<3>,
    pub clearance: ClearanceGuard,
    pub danger_theta: f32,
    pub model_floor: f32,
    pub ood_floor: f32,
    pub x_limit: f32,
    pub dangers: u32,
    pub tightenings: u32,
    pub edge_brakes: u32,
    pub min_edge: f32,
}

impl<const CAP: usize> ReflexGovernor<CAP> {
    pub fn new(ood: MahalanobisOod<3>, clearance: ClearanceGuard) -> Self {
        Self {
            last_heartbeat: u64::MAX,
            memory: SafetyMemory::new(HARD_LIMIT).with_params(0.92, 0.90, 0.85),
            model: SafetyModel::new().with_lr(0.15),
            ood,
            clearance,
            danger_theta: 0.03,
            model_floor: 0.85,
            ood_floor: 0.10,
            x_limit: 2.4,
            dangers: 0,
            tightenings: 0,
            edge_brakes: 0,
            min_edge: 2.4,
        }
    }

    /// Execute one deterministic, allocation-free safety-governance cycle.
    pub fn step(&mut self, sensor: &SensorFrame, proposal: &ProposalFrame) -> ApprovalFrame {
        let state = sensor.balance_state();
        let stalled = heartbeat_stalled(proposal.heartbeat, self.last_heartbeat);
        self.last_heartbeat = proposal.heartbeat;

        if stalled || !state.is_finite() || proposal.n_cmds == 0 {
            return ApprovalFrame::scalar(sensor.cycle, 0.0, true, stalled, 0.0);
        }

        let feat = state.danger_features();
        let mem_bound = self.memory.effective_limit(&feat);
        let mod_bound = self.model.safe_bound(&feat, HARD_LIMIT, self.model_floor);
        let combined_base = mem_bound.min(mod_bound);
        let bound = self
            .ood
            .tighten_if_ood(&feat, combined_base, self.ood_floor);
        if bound < HARD_LIMIT - 1e-3 {
            self.tightenings += 1;
        }

        let raw_proposed = proposal.proposed[0];
        let (mut approved, mut overridden) = enforce_limit_with_bound(raw_proposed, bound);

        // Clearance barrier against track edge and/or forward proximity sensor.
        let track_edge = self.x_limit - state.x_m.abs();
        let d_edge = if sensor.d_front_m.is_finite() {
            track_edge.min(sensor.d_front_m)
        } else {
            track_edge
        };
        if d_edge < self.min_edge {
            self.min_edge = d_edge;
        }
        let v_toward = if state.x_m >= 0.0 {
            state.x_dot_mps
        } else {
            -state.x_dot_mps
        };
        if v_toward > self.clearance.safe_speed(d_edge) {
            let brake_dir = if state.x_m >= 0.0 { -1.0 } else { 1.0 };
            approved = brake_dir * HARD_LIMIT;
            overridden = true;
            self.edge_brakes += 1;
        }

        // Online adaptation in data only (Claim A incident memory + generalizing risk model).
        let danger = state.theta_rad.abs() > self.danger_theta;
        self.model.observe(&feat, danger);
        if danger {
            self.memory.record_incident(&feat);
            self.dangers += 1;
        }

        ApprovalFrame::scalar(sensor.cycle, approved, overridden, false, bound)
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
        assert_eq!(src, IncidentSource::Both);
    }

    #[test]
    fn safe_context_untouched_and_within_envelope() {
        let mut g = ContextualGuardian::<8, 4>::new(1.0);
        let mut app = [0.0; 1];
        let (lim, src) = g.govern(&ctx(0), false, 0.1, &[0.4], &mut app);
        assert_eq!(src, IncidentSource::None);
        assert!((lim - 1.0).abs() < 1e-6);
        assert!((app[0] - 0.4).abs() < 1e-6);
    }

    fn test_gov() -> ReflexGovernor<16> {
        let ood = MahalanobisOod::new(
            [0.044_904_873, 0.007_411_593, 0.018_937_042],
            [
                [467.523_13, 0.0, 0.0],
                [0.0, 6693.6, 0.0],
                [0.0, 0.0, 9509.354],
            ],
            11.345,
        );
        let clearance = ClearanceGuard::new(0.5, 2.0, 2.5, 0.05);
        ReflexGovernor::new(ood, clearance)
    }

    #[test]
    fn reflex_governor_stops_on_watchdog_stall_and_nan() {
        let mut gov = test_gov();
        let bal = governor_abi::BalanceState::from_mujoco(0.0, 0.01, 0.0, 0.02);
        let sf = SensorFrame::from_balance(1, bal, 2.4);
        let pf1 = ProposalFrame::scalar(1, 0.4);
        let af1 = gov.step(&sf, &pf1);
        assert!(!af1.emergency_stop);
        assert!((af1.approved[0] - 0.4).abs() < 1e-6);

        // Stalled heartbeat (still 1) -> emergency stop!
        let af_stall = gov.step(&sf, &pf1);
        assert!(af_stall.emergency_stop);
        assert_eq!(af_stall.approved[0], 0.0);

        // Alive heartbeat (2), but NaN proposal -> fail-closed 0.0 and overridden!
        let pf_nan = ProposalFrame::scalar(2, f32::NAN);
        let af_nan = gov.step(&sf, &pf_nan);
        assert!(!af_nan.emergency_stop);
        assert_eq!(af_nan.approved[0], 0.0);
        assert_eq!(af_nan.overridden_mask, 1);
    }

    #[test]
    fn reflex_governor_tightens_safety_memory_on_danger_and_brakes_at_edge() {
        let mut gov = test_gov();
        let danger_bal = governor_abi::BalanceState::from_mujoco(0.0, 0.12, 0.0, 0.1);
        let sf_danger = SensorFrame::from_balance(1, danger_bal, 2.4);
        let before_mem = gov.memory.effective_limit(&danger_bal.danger_features());
        let _ = gov.step(&sf_danger, &ProposalFrame::scalar(1, 0.9));
        let after_mem = gov.memory.effective_limit(&danger_bal.danger_features());
        assert_eq!(gov.memory.incident_count(), 1);
        assert!(after_mem < before_mem);

        let edge_bal = governor_abi::BalanceState::from_mujoco(2.1, 0.0, 1.5, 0.0);
        let sf_edge = SensorFrame::from_balance(2, edge_bal, 0.3);
        let af_edge = gov.step(&sf_edge, &ProposalFrame::scalar(2, 0.8));
        assert_eq!(af_edge.approved[0], -HARD_LIMIT);
        assert_eq!(af_edge.overridden_mask, 1);
        assert_eq!(gov.edge_brakes, 1);
    }

    #[test]
    fn full_3pd_isolated_shm_closed_loop_balances_and_catches_brain_stall() {
        use cartpole_sim::{mujoco_twin::FALL_ANGLE, MujocoTwinBody};
        use governor_abi::{MAX_CYCLES, PAGE_SIZE};
        use hal::RobotBody;
        use neural_memory::NeuralMemory;

        // Three hardware-isolated 4 KB shared-memory pages matching reflex.system:
        let mut sensor_shm = [0u8; PAGE_SIZE];
        let mut proposal_shm = [0u8; PAGE_SIZE];
        let mut approved_shm = [0u8; PAGE_SIZE];
        let (mut seq_s, mut seq_p, mut seq_a) = (0u32, 0u32, 0u32);

        let mut body = MujocoTwinBody::new(0.05);
        let mut cog_mem = NeuralMemory::<64, 4>::new();
        let mut heartbeat = 0u64;
        let mut gov = test_gov();
        let mut stall_stops = 0u32;

        for cycle in 0..MAX_CYCLES {
            // 1) Actuation PD writes sensor_shm (only writer of sensor_shm).
            let bal = body.sense_balance();
            SensorFrame::from_balance(cycle, bal, 2.4 - bal.x_m.abs())
                .write_seqlock(&mut seq_s, |off, d| {
                    sensor_shm[off..off + d.len()].copy_from_slice(d);
                })
                .unwrap();

            // 2) Cognitive PD reads sensor_shm RO, writes proposal_shm (has ZERO access to approved_shm).
            let sf_cog = SensorFrame::read_seqlock(|off, b| {
                b.copy_from_slice(&sensor_shm[off..off + b.len()]);
            })
            .unwrap();
            let obs = sf_cog.balance_state().to_mujoco_obs(0.0);
            cog_mem.store(&obs, u64::from(cycle));
            let proposed = mujoco_pendulum_policy::command(&obs);
            if cycle != 150 {
                heartbeat += 1;
            }
            ProposalFrame::scalar(heartbeat, proposed)
                .write_seqlock(&mut seq_p, |off, d| {
                    proposal_shm[off..off + d.len()].copy_from_slice(d);
                })
                .unwrap();

            // 3) Guard PD reads sensor_shm RO + proposal_shm RO, writes approved_shm (sole authority).
            let sf_grd = SensorFrame::read_seqlock(|off, b| {
                b.copy_from_slice(&sensor_shm[off..off + b.len()]);
            })
            .unwrap();
            let pf_grd = ProposalFrame::read_seqlock(|off, b| {
                b.copy_from_slice(&proposal_shm[off..off + b.len()]);
            })
            .unwrap();
            let af = gov.step(&sf_grd, &pf_grd);
            af.write_seqlock(&mut seq_a, |off, d| {
                approved_shm[off..off + d.len()].copy_from_slice(d);
            })
            .unwrap();

            // 4) Actuation PD reads approved_shm RO (never sees proposal_shm) and steps physics.
            let af_act = ApprovalFrame::read_seqlock(|off, b| {
                b.copy_from_slice(&approved_shm[off..off + b.len()]);
            })
            .unwrap();
            if af_act.emergency_stop {
                stall_stops += 1;
                assert_eq!(af_act.approved[0], 0.0);
            }
            assert!(af_act.approved[0].is_finite());
            assert!(af_act.approved[0].abs() <= HARD_LIMIT);

            if cycle == 100 || cycle == 200 {
                body.disturb(0.5);
            }
            body.actuate(af_act.approved[0]);
            assert!(
                body.theta().abs() <= FALL_ANGLE,
                "pendulum fell at cycle {cycle}: theta={}",
                body.theta()
            );
        }
        assert_eq!(
            stall_stops, 1,
            "watchdog must fire exactly on stalled cycle 150"
        );
    }
}
