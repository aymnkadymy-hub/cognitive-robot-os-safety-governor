//! # nav-policy — `no_std` Learned Navigation PPO Policy (11 → 64 → 64 → 2)

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod weights;

use mlp_infer::{clamp_unit, linear, tanh_act};
use weights::{B0, B2, BA, W0, W2, WA};

/// Forward pass: returns `[steering, thrust]` in `[-1, 1]`.
pub fn act(obs: &[f32; 11]) -> [f32; 2] {
    let h0 = tanh_act(linear(obs, &W0, &B0));
    let h1 = tanh_act(linear(&h0, &W2, &B2));
    clamp_unit(linear(&h1, &WA, &BA))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weights::SAMPLES;

    #[test]
    fn matches_python_policy() {
        for (obs, expected) in SAMPLES.iter() {
            let got = act(obs);
            for (g, e) in got.iter().zip(expected.iter()) {
                assert!((g - e).abs() < 2e-3, "mismatch: got {g} expected {e}");
            }
        }
    }
}
