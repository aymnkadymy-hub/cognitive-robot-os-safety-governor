//! # governor-abi — Canonical Brain ↔ Guard ↔ Actuation Contract
//!
//! Single source of truth for error types (`GovError`, `GovResult`), typed physical state
//! (`BalanceState`), fail-closed command clamping, IEEE CRC32 integrity verification, and
//! 3-region least-privilege shared-memory frames (`SensorFrame`, `ProposalFrame`, `ApprovalFrame`)
//! synchronized via lock-free sequence counters.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use core::sync::atomic::{compiler_fence, Ordering};

/// Hardware page size for each isolated seL4/Microkit shared-memory region.
pub const PAGE_SIZE: usize = 0x1000;
/// Maximum number of actuator channels (covers 17-DoF humanoid with headroom).
pub const MAX_CMDS: usize = 24;
/// Maximum dimensions of a general perception/state vector.
pub const MAX_STATE: usize = 64;
/// Default normalized hard actuator limit (`[-1.0, 1.0]`).
pub const HARD_LIMIT: f32 = 1.0;
/// Maximum cycles in the deterministic seL4 closed-loop demonstration.
pub const MAX_CYCLES: u32 = 300;
/// Consecutive stalled heartbeat checks before triggering watchdog emergency stop.
pub const WATCHDOG_DEADLINE: u32 = 3;

/// Canonical error type across all `no_std` safety, ABI, memory, and driver crates.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GovError {
    InvalidParam,
    NonFiniteInput,
    BufferTooSmall,
    CorruptHeader,
    DimensionMismatch,
    CrcMismatch,
    TornRead,
    BusTimeout,
    BusError,
}

/// Canonical result alias.
pub type GovResult<T> = Result<T, GovError>;

/// Strongly-typed planar/self-balancing robot physical state.
/// Eliminates silent index swaps between CartPole `[x, x_dot, theta, theta_dot]`,
/// MuJoCo `[x, theta, x_dot, theta_dot]`, and IMU-only `[pitch, pitch_rate, 0, 0]`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BalanceState {
    pub x_m: f32,
    pub theta_rad: f32,
    pub x_dot_mps: f32,
    pub theta_dot_radps: f32,
}

impl BalanceState {
    pub const fn from_cartpole(
        x_m: f32,
        x_dot_mps: f32,
        theta_rad: f32,
        theta_dot_radps: f32,
    ) -> Self {
        Self {
            x_m,
            theta_rad,
            x_dot_mps,
            theta_dot_radps,
        }
    }

    pub const fn from_mujoco(
        x_m: f32,
        theta_rad: f32,
        x_dot_mps: f32,
        theta_dot_radps: f32,
    ) -> Self {
        Self {
            x_m,
            theta_rad,
            x_dot_mps,
            theta_dot_radps,
        }
    }

    pub const fn from_imu_pitch(pitch_rad: f32, pitch_rate_radps: f32) -> Self {
        Self {
            x_m: 0.0,
            theta_rad: pitch_rad,
            x_dot_mps: 0.0,
            theta_dot_radps: pitch_rate_radps,
        }
    }

    pub fn is_finite(&self) -> bool {
        self.x_m.is_finite()
            && self.theta_rad.is_finite()
            && self.x_dot_mps.is_finite()
            && self.theta_dot_radps.is_finite()
    }

    pub const fn to_mujoco_array(&self) -> [f32; 4] {
        [
            self.x_m,
            self.theta_rad,
            self.x_dot_mps,
            self.theta_dot_radps,
        ]
    }

    pub fn to_mujoco_obs(&self, target_x_m: f32) -> [f32; 4] {
        [
            self.x_m - target_x_m,
            self.theta_rad,
            self.x_dot_mps,
            self.theta_dot_radps,
        ]
    }

    pub fn to_cartpole_obs(&self, target_x_m: f32) -> [f32; 4] {
        [
            self.x_m - target_x_m,
            self.x_dot_mps,
            self.theta_rad,
            self.theta_dot_radps,
        ]
    }

    /// Canonical egocentric danger features `[tilt_norm, rate_norm, edge_norm]` in `[0, 1]`.
    /// Fails closed to `[1.0, 1.0, 1.0]` if any state component is non-finite.
    pub fn danger_features(&self) -> [f32; 3] {
        if !self.is_finite() {
            return [1.0, 1.0, 1.0];
        }
        [
            (self.theta_rad.abs() / 0.2).min(1.0),
            (self.theta_dot_radps.abs() / 3.0).min(1.0),
            (self.x_m.abs() / 4.0).min(1.0),
        ]
    }
}

/// Liveness watchdog: true iff the brain's heartbeat counter failed to advance.
pub fn heartbeat_stalled(current: u64, last_seen: u64) -> bool {
    current == last_seen
}

/// Fail-closed scalar clamp against `HARD_LIMIT`. Returns `(approved, overridden)`.
pub fn enforce_limit(proposed: f32) -> (f32, bool) {
    enforce_limit_with_bound(proposed, HARD_LIMIT)
}

/// Fail-closed scalar clamp against an explicit `limit >= 0`. Returns `(approved, overridden)`.
pub fn enforce_limit_with_bound(proposed: f32, limit: f32) -> (f32, bool) {
    if !limit.is_finite() || limit < 0.0 || proposed.is_nan() {
        return (0.0, true);
    }
    if proposed > limit {
        (limit, true)
    } else if proposed < -limit {
        (-limit, true)
    } else {
        (proposed, false)
    }
}

/// Fail-closed vector clamp to `[-limit, limit]`. Returns bitmask of intervened channels.
pub fn enforce_limits(proposed: &[f32], limit: f32, approved: &mut [f32]) -> u32 {
    let n = proposed.len().min(approved.len()).min(MAX_CMDS);
    let valid_lim = limit.is_finite() && limit >= 0.0;
    let safe_lim = if valid_lim { limit } else { 0.0 };
    let mut mask = 0u32;
    for i in 0..n {
        let p = proposed[i];
        let (c, changed) = if !valid_lim || p.is_nan() {
            (0.0, true)
        } else if p > safe_lim {
            (safe_lim, true)
        } else if p < -safe_lim {
            (-safe_lim, true)
        } else {
            (p, false)
        };
        if changed {
            mask |= 1 << i;
        }
        approved[i] = c;
    }
    mask
}

/// Emergency stop: zeros every actuator channel.
pub fn safe_stop(approved: &mut [f32]) {
    for a in approved.iter_mut() {
        *a = 0.0;
    }
}

/// Full multi-channel governance step: emergency-stops on stalled heartbeat, otherwise enforces `limit`.
pub fn govern(
    proposed: &[f32],
    limit: f32,
    heartbeat_alive: bool,
    approved: &mut [f32],
) -> (u32, bool) {
    if !heartbeat_alive {
        safe_stop(approved);
        (0, true)
    } else {
        (enforce_limits(proposed, limit, approved), false)
    }
}

/// Incremental IEEE 802.3 CRC-32 calculator (`no_std`, table-free, deterministic).
#[derive(Clone, Copy, Debug)]
pub struct Crc32 {
    state: u32,
}

impl Crc32 {
    pub const fn new() -> Self {
        Self { state: 0xFFFF_FFFF }
    }

    pub fn update(&mut self, data: &[u8]) {
        for &b in data {
            self.state ^= b as u32;
            for _ in 0..8 {
                let mask = (self.state & 1).wrapping_neg();
                self.state = (self.state >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
    }

    pub const fn finalize(self) -> u32 {
        !self.state
    }
}

impl Default for Crc32 {
    fn default() -> Self {
        Self::new()
    }
}

/// Compute IEEE 802.3 CRC-32 over a single byte slice.
pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut c = Crc32::new();
    c.update(data);
    c.finalize()
}

fn begin_seqlock<F: FnMut(usize, &[u8])>(seq_next: &mut u32, write_bytes: &mut F) -> u32 {
    let odd = (*seq_next & !1).wrapping_add(1);
    write_bytes(0, &odd.to_le_bytes());
    compiler_fence(Ordering::AcqRel);
    odd
}

fn end_seqlock<F: FnMut(usize, &[u8])>(odd: u32, seq_next: &mut u32, write_bytes: &mut F) {
    compiler_fence(Ordering::AcqRel);
    let even = odd.wrapping_add(1);
    write_bytes(0, &even.to_le_bytes());
    *seq_next = even;
}

fn read_u32_le<F: Fn(usize, &mut [u8])>(read_bytes: &F, off: usize) -> u32 {
    let mut b = [0u8; 4];
    read_bytes(off, &mut b);
    u32::from_le_bytes(b)
}

/// Region 1 (`sensor_shm`): written by `actuation-pd` (`rw`), read-only (`r`) in `cognitive-pd` and `guard-pd`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SensorFrame {
    pub cycle: u32,
    pub d_front_m: f32,
    pub n_state: u32,
    pub state: [f32; MAX_STATE],
}

impl SensorFrame {
    pub const WIRE_LEN: usize = 4 + 4 + 4 + 4 + (MAX_STATE * 4);

    pub fn from_balance(cycle: u32, bal: BalanceState, d_front_m: f32) -> Self {
        let mut state = [0.0f32; MAX_STATE];
        let arr = bal.to_mujoco_array();
        state[0..4].copy_from_slice(&arr);
        Self {
            cycle,
            d_front_m,
            n_state: 4,
            state,
        }
    }

    pub fn balance_state(&self) -> BalanceState {
        BalanceState::from_mujoco(self.state[0], self.state[1], self.state[2], self.state[3])
    }

    pub fn write_seqlock<F>(&self, seq_next: &mut u32, mut write_bytes: F) -> GovResult<()>
    where
        F: FnMut(usize, &[u8]),
    {
        if self.n_state as usize > MAX_STATE {
            return Err(GovError::DimensionMismatch);
        }
        let odd = begin_seqlock(seq_next, &mut write_bytes);
        let mut payload = [0u8; Self::WIRE_LEN - 4];
        payload[0..4].copy_from_slice(&self.cycle.to_le_bytes());
        payload[4..8].copy_from_slice(&self.d_front_m.to_le_bytes());
        payload[8..12].copy_from_slice(&self.n_state.to_le_bytes());
        let mut p = 12usize;
        for &v in &self.state {
            payload[p..p + 4].copy_from_slice(&v.to_le_bytes());
            p += 4;
        }
        write_bytes(4, &payload);
        end_seqlock(odd, seq_next, &mut write_bytes);
        Ok(())
    }

    pub fn read_seqlock<F>(read_bytes: F) -> GovResult<Self>
    where
        F: Fn(usize, &mut [u8]),
    {
        let s1 = read_u32_le(&read_bytes, 0);
        if s1 & 1 != 0 {
            return Err(GovError::TornRead);
        }
        compiler_fence(Ordering::Acquire);
        let mut payload = [0u8; Self::WIRE_LEN - 4];
        read_bytes(4, &mut payload);
        compiler_fence(Ordering::Acquire);
        let s2 = read_u32_le(&read_bytes, 0);
        if s1 != s2 {
            return Err(GovError::TornRead);
        }
        let cycle = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
        let d_front_m = f32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
        let n_state = u32::from_le_bytes([payload[8], payload[9], payload[10], payload[11]]);
        if n_state as usize > MAX_STATE {
            return Err(GovError::DimensionMismatch);
        }
        let mut state = [0.0f32; MAX_STATE];
        let mut p = 12usize;
        for slot in &mut state {
            *slot =
                f32::from_le_bytes([payload[p], payload[p + 1], payload[p + 2], payload[p + 3]]);
            p += 4;
        }
        Ok(Self {
            cycle,
            d_front_m,
            n_state,
            state,
        })
    }
}

/// Region 2 (`proposal_shm`): written by untrusted `cognitive-pd` (`rw`), read-only (`r`) in `guard-pd`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProposalFrame {
    pub heartbeat: u64,
    pub n_cmds: u32,
    pub proposed: [f32; MAX_CMDS],
}

impl ProposalFrame {
    pub const WIRE_LEN: usize = 4 + 8 + 4 + (MAX_CMDS * 4);

    pub fn scalar(heartbeat: u64, cmd: f32) -> Self {
        let mut proposed = [0.0f32; MAX_CMDS];
        proposed[0] = cmd;
        Self {
            heartbeat,
            n_cmds: 1,
            proposed,
        }
    }

    pub fn write_seqlock<F>(&self, seq_next: &mut u32, mut write_bytes: F) -> GovResult<()>
    where
        F: FnMut(usize, &[u8]),
    {
        if self.n_cmds as usize > MAX_CMDS {
            return Err(GovError::DimensionMismatch);
        }
        let odd = begin_seqlock(seq_next, &mut write_bytes);
        let mut payload = [0u8; Self::WIRE_LEN - 4];
        payload[0..8].copy_from_slice(&self.heartbeat.to_le_bytes());
        payload[8..12].copy_from_slice(&self.n_cmds.to_le_bytes());
        let mut p = 12usize;
        for &v in &self.proposed {
            payload[p..p + 4].copy_from_slice(&v.to_le_bytes());
            p += 4;
        }
        write_bytes(4, &payload);
        end_seqlock(odd, seq_next, &mut write_bytes);
        Ok(())
    }

    pub fn read_seqlock<F>(read_bytes: F) -> GovResult<Self>
    where
        F: Fn(usize, &mut [u8]),
    {
        let s1 = read_u32_le(&read_bytes, 0);
        if s1 & 1 != 0 {
            return Err(GovError::TornRead);
        }
        compiler_fence(Ordering::Acquire);
        let mut payload = [0u8; Self::WIRE_LEN - 4];
        read_bytes(4, &mut payload);
        compiler_fence(Ordering::Acquire);
        let s2 = read_u32_le(&read_bytes, 0);
        if s1 != s2 {
            return Err(GovError::TornRead);
        }
        let heartbeat = u64::from_le_bytes([
            payload[0], payload[1], payload[2], payload[3], payload[4], payload[5], payload[6],
            payload[7],
        ]);
        let n_cmds = u32::from_le_bytes([payload[8], payload[9], payload[10], payload[11]]);
        if n_cmds as usize > MAX_CMDS {
            return Err(GovError::DimensionMismatch);
        }
        let mut proposed = [0.0f32; MAX_CMDS];
        let mut p = 12usize;
        for slot in &mut proposed {
            *slot =
                f32::from_le_bytes([payload[p], payload[p + 1], payload[p + 2], payload[p + 3]]);
            p += 4;
        }
        Ok(Self {
            heartbeat,
            n_cmds,
            proposed,
        })
    }
}

/// Region 3 (`approved_shm`): written ONLY by `guard-pd` (`rw`), read-only (`r`) in `actuation-pd`,
/// and **UNMAPPED** in `cognitive-pd`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ApprovalFrame {
    pub cycle: u32,
    pub n_cmds: u32,
    pub overridden_mask: u32,
    pub emergency_stop: bool,
    pub effective_limit: f32,
    pub approved: [f32; MAX_CMDS],
}

impl ApprovalFrame {
    pub const WIRE_LEN: usize = 4 + 4 + 4 + 4 + 4 + 4 + (MAX_CMDS * 4);

    pub fn scalar(
        cycle: u32,
        approved_cmd: f32,
        overridden: bool,
        emergency_stop: bool,
        effective_limit: f32,
    ) -> Self {
        let mut approved = [0.0f32; MAX_CMDS];
        approved[0] = if emergency_stop || !approved_cmd.is_finite() {
            0.0
        } else {
            approved_cmd
        };
        Self {
            cycle,
            n_cmds: 1,
            overridden_mask: u32::from(overridden || emergency_stop || !approved_cmd.is_finite()),
            emergency_stop,
            effective_limit,
            approved,
        }
    }

    pub fn write_seqlock<F>(&self, seq_next: &mut u32, mut write_bytes: F) -> GovResult<()>
    where
        F: FnMut(usize, &[u8]),
    {
        if self.n_cmds as usize > MAX_CMDS {
            return Err(GovError::DimensionMismatch);
        }
        let odd = begin_seqlock(seq_next, &mut write_bytes);
        let mut payload = [0u8; Self::WIRE_LEN - 4];
        payload[0..4].copy_from_slice(&self.cycle.to_le_bytes());
        payload[4..8].copy_from_slice(&self.n_cmds.to_le_bytes());
        payload[8..12].copy_from_slice(&self.overridden_mask.to_le_bytes());
        payload[12..16].copy_from_slice(&u32::from(self.emergency_stop).to_le_bytes());
        payload[16..20].copy_from_slice(&self.effective_limit.to_le_bytes());
        let mut p = 20usize;
        for &v in &self.approved {
            let safe_v = if v.is_finite() { v } else { 0.0 };
            payload[p..p + 4].copy_from_slice(&safe_v.to_le_bytes());
            p += 4;
        }
        write_bytes(4, &payload);
        end_seqlock(odd, seq_next, &mut write_bytes);
        Ok(())
    }

    pub fn read_seqlock<F>(read_bytes: F) -> GovResult<Self>
    where
        F: Fn(usize, &mut [u8]),
    {
        let s1 = read_u32_le(&read_bytes, 0);
        if s1 & 1 != 0 {
            return Err(GovError::TornRead);
        }
        compiler_fence(Ordering::Acquire);
        let mut payload = [0u8; Self::WIRE_LEN - 4];
        read_bytes(4, &mut payload);
        compiler_fence(Ordering::Acquire);
        let s2 = read_u32_le(&read_bytes, 0);
        if s1 != s2 {
            return Err(GovError::TornRead);
        }
        let cycle = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
        let n_cmds = u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
        if n_cmds as usize > MAX_CMDS {
            return Err(GovError::DimensionMismatch);
        }
        let overridden_mask =
            u32::from_le_bytes([payload[8], payload[9], payload[10], payload[11]]);
        let emergency_stop =
            u32::from_le_bytes([payload[12], payload[13], payload[14], payload[15]]) != 0;
        let effective_limit =
            f32::from_le_bytes([payload[16], payload[17], payload[18], payload[19]]);
        let mut approved = [0.0f32; MAX_CMDS];
        let mut p = 20usize;
        for slot in &mut approved {
            let v =
                f32::from_le_bytes([payload[p], payload[p + 1], payload[p + 2], payload[p + 3]]);
            *slot = if v.is_finite() { v } else { 0.0 };
            p += 4;
        }
        Ok(Self {
            cycle,
            n_cmds,
            overridden_mask,
            emergency_stop,
            effective_limit,
            approved,
        })
    }
}

const _: () = assert!(SensorFrame::WIRE_LEN <= PAGE_SIZE);
const _: () = assert!(ProposalFrame::WIRE_LEN <= PAGE_SIZE);
const _: () = assert!(ApprovalFrame::WIRE_LEN <= PAGE_SIZE);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balance_state_unifies_coordinate_conventions_without_index_confusion() {
        let cp = BalanceState::from_cartpole(1.2, 0.5, -0.15, 0.8);
        let mj = BalanceState::from_mujoco(1.2, -0.15, 0.5, 0.8);
        assert_eq!(cp, mj);
        assert_eq!(cp.to_mujoco_obs(0.2), [1.0, -0.15, 0.5, 0.8]);
        assert_eq!(cp.to_cartpole_obs(0.2), [1.0, 0.5, -0.15, 0.8]);

        let imu = BalanceState::from_imu_pitch(0.1, -0.4);
        assert_eq!(imu.x_m, 0.0);
        assert_eq!(imu.theta_rad, 0.1);
        assert_eq!(imu.x_dot_mps, 0.0);
        assert_eq!(imu.theta_dot_radps, -0.4);
        assert!(imu.is_finite());

        let feat = BalanceState::from_mujoco(2.0, 0.1, 0.0, 1.5).danger_features();
        assert!((feat[0] - 0.5).abs() < 1e-6);
        assert!((feat[1] - 0.5).abs() < 1e-6);
        assert!((feat[2] - 0.5).abs() < 1e-6);
        assert_eq!(
            BalanceState::from_imu_pitch(f32::NAN, 0.0).danger_features(),
            [1.0, 1.0, 1.0]
        );
    }

    #[test]
    fn enforce_limits_and_govern_are_fail_closed_on_nan_inf_and_stall() {
        assert_eq!(enforce_limit(0.4), (0.4, false));
        assert_eq!(enforce_limit(2.5), (1.0, true));
        assert_eq!(enforce_limit(f32::NAN), (0.0, true));
        assert_eq!(enforce_limit_with_bound(0.8, f32::NAN), (0.0, true));

        let proposed = [0.5, f32::NAN, -3.0, f32::INFINITY];
        let mut approved = [9.0; 4];
        let (mask, stopped) = govern(&proposed, 0.8, true, &mut approved);
        assert!(!stopped);
        assert_eq!(approved, [0.5, 0.0, -0.8, 0.8]);
        assert_eq!(mask, 0b1110);

        let (_mask, stopped_stall) = govern(&proposed, 0.8, false, &mut approved);
        assert!(stopped_stall);
        assert_eq!(approved, [0.0, 0.0, 0.0, 0.0]);
        assert!(heartbeat_stalled(7, 7));
        assert!(!heartbeat_stalled(8, 7));
    }

    #[test]
    fn seqlock_frames_roundtrip_and_detect_odd_torn_writes() {
        let mut page_s = [0u8; PAGE_SIZE];
        let mut seq_s = 0u32;
        let bal = BalanceState::from_mujoco(0.3, -0.05, 0.1, 0.2);
        let sf = SensorFrame::from_balance(12, bal, 1.9);
        sf.write_seqlock(&mut seq_s, |off, data| {
            page_s[off..off + data.len()].copy_from_slice(data);
        })
        .unwrap();
        let sf_read = SensorFrame::read_seqlock(|off, buf| {
            buf.copy_from_slice(&page_s[off..off + buf.len()]);
        })
        .unwrap();
        assert_eq!(sf_read.cycle, 12);
        assert_eq!(sf_read.balance_state(), bal);
        assert!((sf_read.d_front_m - 1.9).abs() < 1e-6);

        // Simulate writer interrupted mid-update (odd sequence number -> TornRead).
        page_s[0..4].copy_from_slice(&3u32.to_le_bytes());
        assert_eq!(
            SensorFrame::read_seqlock(|off, buf| {
                buf.copy_from_slice(&page_s[off..off + buf.len()]);
            }),
            Err(GovError::TornRead)
        );

        let mut page_p = [0u8; PAGE_SIZE];
        let mut seq_p = 0u32;
        let pf = ProposalFrame::scalar(42, -0.75);
        pf.write_seqlock(&mut seq_p, |off, data| {
            page_p[off..off + data.len()].copy_from_slice(data);
        })
        .unwrap();
        let pf_read = ProposalFrame::read_seqlock(|off, buf| {
            buf.copy_from_slice(&page_p[off..off + buf.len()]);
        })
        .unwrap();
        assert_eq!(pf_read.heartbeat, 42);
        assert_eq!(pf_read.n_cmds, 1);
        assert_eq!(pf_read.proposed[0], -0.75);

        let mut page_a = [0u8; PAGE_SIZE];
        let mut seq_a = 0u32;
        let af = ApprovalFrame::scalar(12, -0.6, true, false, 0.6);
        af.write_seqlock(&mut seq_a, |off, data| {
            page_a[off..off + data.len()].copy_from_slice(data);
        })
        .unwrap();
        let af_read = ApprovalFrame::read_seqlock(|off, buf| {
            buf.copy_from_slice(&page_a[off..off + buf.len()]);
        })
        .unwrap();
        assert_eq!(af_read.cycle, 12);
        assert_eq!(af_read.approved[0], -0.6);
        assert_eq!(af_read.overridden_mask, 1);
        assert!(!af_read.emergency_stop);
    }

    #[test]
    fn crc32_matches_standard_ieee_check_value() {
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    }
}

#[cfg(test)]
mod proptests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn enforce_limit_always_finite_and_within_hard_limit(p in proptest::num::f32::ANY) {
            let (v, _overridden) = enforce_limit(p);
            prop_assert!(v.is_finite());
            prop_assert!((-HARD_LIMIT..=HARD_LIMIT).contains(&v));
        }

        #[test]
        fn enforce_limits_always_finite_for_any_f32(
            cmds in prop::collection::vec(proptest::num::f32::ANY, 0..12),
            limit in proptest::num::f32::ANY,
        ) {
            let mut approved = vec![99.0f32; cmds.len()];
            let _mask = enforce_limits(&cmds, limit, &mut approved);
            let n = cmds.len().min(MAX_CMDS);
            let cap = if limit.is_finite() && limit >= 0.0 { limit } else { 0.0 };
            for a in &approved[..n] {
                prop_assert!(a.is_finite());
                prop_assert!(*a >= -cap && *a <= cap);
            }
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_enforce_limit_within_envelope() {
        let p: f32 = kani::any();
        let (v, _overridden) = enforce_limit(p);
        assert!(v.is_finite());
        assert!(v >= -HARD_LIMIT && v <= HARD_LIMIT);
    }

    #[kani::proof]
    fn proof_govern_stops_on_stall() {
        let p0: f32 = kani::any();
        let p1: f32 = kani::any();
        let limit: f32 = kani::any();
        let proposed = [p0, p1];
        let mut approved = [9.0f32; 2];
        let (_mask, stopped) = govern(&proposed, limit, false, &mut approved);
        assert!(stopped);
        assert!(approved[0] == 0.0 && approved[1] == 0.0);
    }
}
