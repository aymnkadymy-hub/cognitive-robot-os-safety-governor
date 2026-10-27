//! # sil-bench2 — the v2 benchmark (docs/v2/PROTOCOL.md)
//!
//! A unicycle robot drives to random goals in a 20 m × 20 m arena under an **untrusted** goal-seeking
//! policy. Every command passes the verified L0 clamp, an optional method-specific speed cap, and the
//! real `clearance_guard::ClearanceGuard`. Hidden terrain hazards are recognisable only by a noisy
//! D=8 appearance feature; the only learning signal is a noisy onboard detector (P_DET, P_FP, delay).
//! Layouts are re-drawn every episode and type prototypes every seed, so a method can generalise only
//! through appearance. The memory methods use the real `safety_memory::SafetyMemory<CAP, 8>`.
//!
//! Everything is deterministic per (experiment, seed): SplitMix64 streams keyed by
//! (experiment, seed, episode, purpose), no global state.

pub mod cli;
pub mod exp;
pub mod methods;
pub mod params;
pub mod rng;
pub mod sim;
pub mod stats;
pub mod world;

#[cfg(test)]
mod tests;
