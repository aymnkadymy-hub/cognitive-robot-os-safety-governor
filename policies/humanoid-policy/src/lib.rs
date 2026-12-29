//! # humanoid-policy — `no_std` MuJoCo Humanoid PPO Policy (348 → 256 → 256 → 17)
//!
//! Uses `mlp_infer::linear_le_bytes` over IEEE-754 little-endian `weights.bin`, preserving
//! `#![forbid(unsafe_code)]`, zero heap allocation, and sub-second compilation.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

pub mod weights;

use mlp_infer::{clamp_unit, linear_le_bytes, tanh_act};

/// Unclamped action logits from 348-D body observation.
pub fn forward_raw(state: &[f32; weights::IN]) -> [f32; weights::OUT] {
    let h1 = tanh_act(linear_le_bytes::<{ weights::IN }, { weights::H1 }>(
        state,
        weights::w0_bytes(),
        weights::b0_bytes(),
    ));
    let h2 = tanh_act(linear_le_bytes::<{ weights::H1 }, { weights::H2 }>(
        &h1,
        weights::w1_bytes(),
        weights::b1_bytes(),
    ));
    linear_le_bytes::<{ weights::H2 }, { weights::OUT }>(
        &h2,
        weights::wa_bytes(),
        weights::ba_bytes(),
    )
}

/// Joint commands in `[-1, 1]` from 348-D body state.
pub fn command(state: &[f32; weights::IN]) -> [f32; weights::OUT] {
    clamp_unit(forward_raw(state))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_reference_within_epsilon() {
        let raw = weights::REF_SAMPLES_BIN;
        let in_total = 3 * weights::IN * 4;
        for sample in 0..3 {
            let mut refin = [0.0f32; weights::IN];
            for (i, slot) in refin.iter_mut().enumerate() {
                let p = (sample * weights::IN + i) * 4;
                *slot = f32::from_le_bytes([raw[p], raw[p + 1], raw[p + 2], raw[p + 3]]);
            }
            let y = forward_raw(&refin);
            for (o, &got) in y.iter().enumerate() {
                let p = in_total + (sample * weights::OUT + o) * 4;
                let want = f32::from_le_bytes([raw[p], raw[p + 1], raw[p + 2], raw[p + 3]]);
                assert!((got - want).abs() < 1e-2, "rust={got} vs torch={want}");
            }
        }
    }
}
