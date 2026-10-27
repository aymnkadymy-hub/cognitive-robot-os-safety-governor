//! # brain-os-abi — Brain ↔ OS contract (generalised)
//!
//! Standard interface connecting **any learned brain** (policy with one output or 17 joints) to the seL4 kernel,
//! via a **shared memory region** + **deterministic safety logic**. Generalises `reflex-abi` (single command) to
//! a command vector, making it suitable for the pendulum, arm, and humanoid under the same contract.
//! `no_std`, `unsafe`-free.
//!
//! ## Contract flow (each cycle)
//! 1. **Brain** (cognitive layer, lower priority) writes: `STATE` (perception), `PROPOSED[n]` (proposed commands), `HEARTBEAT`.
//! 2. **Guard** (system, higher priority) reads, deterministically enforces safety limits, writes `APPROVED[n]` + `OVERRIDDEN` bitmask.
//! 3. **Executor** applies `APPROVED` only to actuators. If brain freezes (watchdog) → safe stop (zeros).
//!
//! The final decision over actuators **always belongs to the deterministic guard** — regardless of how smart or erroneous the brain is.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

/// Maximum number of supported commands (joints) — covers the humanoid (17).
pub const MAX_CMDS: usize = 24;
/// Maximum dimensions of the state/perception vector.
pub const MAX_STATE: usize = 64;

/// Default hard limit for each (normalised) command — enforced by the guard.
pub const DEFAULT_LIMIT: f32 = 1.0;
/// Number of cycles without a heartbeat before the brain is considered frozen.
pub const WATCHDOG_DEADLINE: u32 = 3;

// ===== Shared memory layout (byte offsets) — binary contract =====
pub const OFF_HEARTBEAT: usize = 0; // u64: brain heartbeat
pub const OFF_NCMDS: usize = 8; // u32: number of active commands (n ≤ MAX_CMDS)
pub const OFF_NSTATE: usize = 12; // u32: active state dimensions
pub const OFF_CYCLE: usize = 16; // u32: cycle counter
pub const OFF_STATE: usize = 24; // [f32; MAX_STATE]: perception (brain writes)
pub const OFF_PROPOSED: usize = OFF_STATE + 4 * MAX_STATE; // [f32; MAX_CMDS]: proposed commands
pub const OFF_APPROVED: usize = OFF_PROPOSED + 4 * MAX_CMDS; // [f32; MAX_CMDS]: approved commands (guard)
pub const OFF_OVERRIDDEN: usize = OFF_APPROVED + 4 * MAX_CMDS; // u32: bitmask of clipped commands
/// Total size of the shared region (aligned).
pub const REGION_SIZE: usize = (OFF_OVERRIDDEN + 4 + 63) & !63;

// Compile-time checks: fields do not overlap and the region is large enough.
const _: () = assert!(OFF_PROPOSED >= OFF_STATE + 4 * MAX_STATE);
const _: () = assert!(OFF_APPROVED >= OFF_PROPOSED + 4 * MAX_CMDS);
const _: () = assert!(OFF_OVERRIDDEN >= OFF_APPROVED + 4 * MAX_CMDS);
const _: () = assert!(REGION_SIZE >= OFF_OVERRIDDEN + 4);

/// Enforce the safety limit on each command: clips to `[-limit, limit]`, returns bitmask of clipped commands.
/// Pure, deterministic, and branch-free on data in the hot path — suitable for bounded-time execution.
///
/// **Fail-closed on IEEE-754 specials:** a non-finite proposal (NaN, ±∞) is replaced by `0.0` and its
/// bit is set in the returned mask (it was overridden). A limit that is not a finite positive number
/// (NaN, ±∞, ≤ 0) is treated as `0.0`, so every command is driven to zero. Hence, for **every** f32
/// input, each approved value is finite and `|approved[i]| ≤ max(limit, 0)` when `limit` is finite.
pub fn enforce_limits(proposed: &[f32], limit: f32, approved: &mut [f32]) -> u32 {
    let limit = if limit > 0.0 && limit.is_finite() {
        limit
    } else {
        0.0
    };
    let n = proposed.len().min(approved.len()).min(MAX_CMDS);
    let mut mask = 0u32;
    for i in 0..n {
        let p = proposed[i];
        let c = if !p.is_finite() {
            0.0
        } else if p > limit {
            limit
        } else if p < -limit {
            -limit
        } else {
            p
        };
        // `c != p` is also true for a sanitised NaN (NaN ≠ 0) or ±∞ (∞ ≠ 0), so both are flagged.
        if c != p {
            mask |= 1 << i;
        }
        approved[i] = c;
    }
    mask
}

/// Safe stop: all commands set to zero (on brain freeze or emergency).
pub fn safe_stop(approved: &mut [f32]) {
    for a in approved.iter_mut() {
        *a = 0.0;
    }
}

/// Has the brain frozen? (heartbeat unchanged since last observation).
pub fn heartbeat_stalled(current: u64, last_seen: u64) -> bool {
    current == last_seen
}

/// Full guard decision: if brain is frozen → safe stop; otherwise → enforce limits.
/// Returns (clipped bitmask, whether emergency stop was triggered).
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_each_command_independently() {
        let proposed = [0.5, 2.0, -3.0, 0.9];
        let mut approved = [0.0; 4];
        let mask = enforce_limits(&proposed, 1.0, &mut approved);
        assert_eq!(approved, [0.5, 1.0, -1.0, 0.9]);
        assert_eq!(mask, 0b0110); // commands 1 and 2 were clipped
    }

    #[test]
    fn safe_within_limits_passes_through() {
        let proposed = [0.1, -0.2, 0.3];
        let mut approved = [9.0; 3];
        let mask = enforce_limits(&proposed, 1.0, &mut approved);
        assert_eq!(mask, 0);
        assert_eq!(approved, [0.1, -0.2, 0.3]);
    }

    #[test]
    fn govern_emergency_stops_on_stall() {
        let proposed = [0.9, -0.9, 0.5];
        let mut approved = [0.0; 3];
        let (_, stopped) = govern(&proposed, 1.0, false, &mut approved);
        assert!(stopped);
        assert_eq!(approved, [0.0, 0.0, 0.0]); // full safe stop
    }

    #[test]
    fn govern_enforces_when_alive() {
        let proposed = [5.0, 0.2];
        let mut approved = [0.0; 2];
        let (mask, stopped) = govern(&proposed, 1.0, true, &mut approved);
        assert!(!stopped);
        assert_eq!(approved, [1.0, 0.2]);
        assert_eq!(mask, 0b01);
    }

    #[test]
    fn heartbeat_detection() {
        assert!(heartbeat_stalled(5, 5));
        assert!(!heartbeat_stalled(6, 5));
    }

    // Regression (audit thm1-nan-passthrough / nan-command-escapes-envelope): a NaN or ±∞ proposal used
    // to be copied to `approved` unchanged (NaN ∉ B₀). It must now become 0 and be flagged as overridden.
    #[test]
    fn enforce_limits_non_finite_becomes_zero_and_flagged() {
        let proposed = [f32::NAN, 0.5, f32::INFINITY, f32::NEG_INFINITY];
        let mut approved = [7.0; 4];
        let mask = enforce_limits(&proposed, 1.0, &mut approved);
        assert_eq!(approved, [0.0, 0.5, 0.0, 0.0]);
        assert_eq!(mask, 0b1101);
    }

    // Regression: a NaN / negative / infinite limit used to let every command through unclipped
    // (`p > NaN` is false). It must now act as limit 0 (full stop).
    #[test]
    fn enforce_limits_bad_limit_means_stop() {
        for lim in [f32::NAN, -1.0, f32::INFINITY, f32::NEG_INFINITY] {
            let mut approved = [9.0; 3];
            let mask = enforce_limits(&[0.7, -0.3, 0.0], lim, &mut approved);
            for a in approved {
                assert_eq!(a, 0.0, "limit {lim} must stop every command");
            }
            assert_eq!(mask, 0b011);
        }
    }
}

// ===== proptest properties: verified against thousands of random inputs =====
#[cfg(test)]
mod proptests {
    use super::*;
    use proptest::prelude::*;

    fn finite_cmds() -> impl Strategy<Value = Vec<f32>> {
        prop::collection::vec(-1000.0f32..1000.0, 0..8usize)
    }

    /// Edge-biased f32: NaN, ±∞, ±0, subnormals, huge values, plus any bit pattern.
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
            any::<f32>(),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4096))]

        /// **Containment for every f32 input (Theorem 1 over IEEE-754):** every approved command is
        /// finite and within `[-L, L]` where `L` is the sanitised limit; non-finite proposals are
        /// zeroed and flagged.
        #[test]
        fn enforce_limits_contains_any_f32(
            cmds in prop::collection::vec(any_f32(), 0..30usize),
            limit in any_f32(),
        ) {
            let mut approved = vec![0.0f32; cmds.len()];
            let mask = enforce_limits(&cmds, limit, &mut approved);
            let l = if limit > 0.0 && limit.is_finite() { limit } else { 0.0 };
            let n = cmds.len().min(MAX_CMDS);
            for i in 0..n {
                prop_assert!(approved[i].is_finite(), "approved[{i}] = {} not finite", approved[i]);
                prop_assert!(approved[i].abs() <= l, "approved[{i}] = {} outside ±{l}", approved[i]);
                if !cmds[i].is_finite() {
                    prop_assert_eq!(approved[i], 0.0);
                    prop_assert!((mask >> i) & 1 == 1, "non-finite command {i} not flagged");
                }
            }
        }

        /// For finite inputs and limit ≥ 0: every approved command is within [-limit, limit] and the clipped bitmask is consistent.
        #[test]
        fn enforce_limits_bounds_finite(cmds in finite_cmds(), limit in 0.0f32..1000.0) {
            let mut approved = vec![0.0f32; cmds.len()];
            let mask = enforce_limits(&cmds, limit, &mut approved);
            let n = cmds.len().min(MAX_CMDS);
            for i in 0..n {
                prop_assert!(approved[i] >= -limit && approved[i] <= limit);
                prop_assert_eq!(((mask >> i) & 1) == 1, approved[i] != cmds[i]);
            }
        }

        /// govern: on brain freeze → all commands zero (safe stop) regardless of proposed values.
        #[test]
        fn govern_stops_when_stalled(cmds in finite_cmds(), limit in 0.0f32..1000.0) {
            let mut approved = vec![9.9f32; cmds.len()];
            let (_mask, stopped) = govern(&cmds, limit, false, &mut approved);
            prop_assert!(stopped);
            for a in &approved {
                prop_assert_eq!(*a, 0.0);
            }
        }

        /// watchdog: frozen ⟺ counter did not advance.
        #[test]
        fn heartbeat_stalled_iff_unchanged(current in any::<u64>(), last in any::<u64>()) {
            prop_assert_eq!(heartbeat_stalled(current, last), current == last);
        }
    }
}

// ===== Kani proofs: formal verification (run with `cargo kani`; excluded from normal builds) =====
#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proof: for **every** f32 command (NaN and ±∞ included) and every f32 limit, each approved
    /// command is finite and within the sanitised envelope `[-L, L]`, `L = limit` if finite and > 0,
    /// else 0.
    #[kani::proof]
    fn proof_enforce_limits_bounds_all_f32() {
        let p0: f32 = kani::any();
        let p1: f32 = kani::any();
        let limit: f32 = kani::any();
        let proposed = [p0, p1];
        let mut approved = [0.0f32; 2];
        let _ = enforce_limits(&proposed, limit, &mut approved);
        let l = if limit > 0.0 && limit.is_finite() {
            limit
        } else {
            0.0
        };
        for a in approved.iter() {
            assert!(a.is_finite() && *a >= -l && *a <= l);
        }
    }

    /// Proof: brain freeze ⇒ full safe stop (zeros).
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
