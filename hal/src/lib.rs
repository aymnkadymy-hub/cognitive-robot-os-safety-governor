//! # hal — Pure Robot Body Hardware Abstraction Layer
//!
//! Hardware-agnostic sensing and actuation contract with **zero** simulation dependencies.
//! Simulation twins (`cartpole-sim`) and physical hardware drivers (`pi4-body`) depend inward
//! on `hal` (Dependency Inversion), sharing the typed `BalanceState` contract so coordinate-order
//! mismatches across backends are unrepresentable.

#![no_std]
#![forbid(unsafe_code)]

pub use governor_abi::{BalanceState, GovError, GovResult};

/// Unified robot body contract: sense typed physical state and apply a normalized actuator command.
pub trait RobotBody {
    /// Sense the current physical state in canonical SI units (`BalanceState`).
    fn sense_balance(&self) -> BalanceState;

    /// Canonical 4-element representation `[x_m, theta_rad, x_dot_mps, theta_dot_radps]`.
    fn sense(&self) -> [f32; 4] {
        self.sense_balance().to_mujoco_array()
    }

    /// Apply a normalized motion command in `[-1.0, 1.0]` (already approved by the safety governor).
    fn actuate(&mut self, command: f32);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DummyBody {
        bal: BalanceState,
        last_cmd: f32,
    }

    impl RobotBody for DummyBody {
        fn sense_balance(&self) -> BalanceState {
            self.bal
        }
        fn actuate(&mut self, command: f32) {
            self.last_cmd = command;
        }
    }

    #[test]
    fn trait_exposes_canonical_mujoco_order_from_typed_state() {
        let mut b = DummyBody {
            bal: BalanceState::from_cartpole(0.5, 1.2, -0.1, 0.3),
            last_cmd: 0.0,
        };
        assert_eq!(b.sense(), [0.5, -0.1, 1.2, 0.3]);
        b.actuate(0.75);
        assert_eq!(b.last_cmd, 0.75);
    }
}
