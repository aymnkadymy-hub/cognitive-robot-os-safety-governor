//! # walker-policy — `no_std` MuJoCo Walker2d PPO Policy (17 → 64 → 64 → 6)

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

pub mod weights;

use mlp_infer::{clamp_unit, linear, tanh_act};

/// Unclamped output logits (exposed for reference verification).
pub fn forward_raw(state: &[f32; weights::IN]) -> [f32; weights::OUT] {
    let h1 = tanh_act(linear(state, &weights::W0, &weights::B0));
    let h2 = tanh_act(linear(&h1, &weights::W1, &weights::B1));
    linear(&h2, &weights::WA, &weights::BA)
}

/// Joint commands in `[-1, 1]` from 17-D body state.
pub fn command(state: &[f32; weights::IN]) -> [f32; weights::OUT] {
    clamp_unit(forward_raw(state))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_reference_within_epsilon() {
        for (refin, refout) in weights::REF_IN.iter().zip(weights::REF_OUT.iter()) {
            let y = forward_raw(refin);
            for (got, want) in y.iter().zip(refout.iter()) {
                assert!((got - want).abs() < 1e-2, "rust={} vs torch={}", got, want);
            }
        }
    }
}
