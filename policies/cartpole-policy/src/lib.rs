//! # cartpole-policy — `no_std` Trained CartPole Balancing Policy (4 → 32 → 1)

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

pub mod weights;

use mlp_infer::{linear, relu};

/// Control command from system state `[x, x_dot, theta, theta_dot]`.
pub fn command(state: &[f32; weights::IN]) -> f32 {
    let h = relu(linear(state, &weights::W1, &weights::B1));
    linear(&h, &weights::W2, &weights::B2)[0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_reference_within_epsilon() {
        for (refin, refout) in weights::REF_IN.iter().zip(weights::REF_OUT.iter()) {
            let y = command(refin);
            assert!(
                (y - refout[0]).abs() < 1e-3,
                "rust={} vs numpy={}",
                y,
                refout[0]
            );
        }
    }
}
