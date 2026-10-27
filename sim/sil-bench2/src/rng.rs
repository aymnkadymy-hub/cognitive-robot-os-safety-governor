//! Deterministic randomness: SplitMix64 streams derived from a key tuple
//! (experiment, seed, episode, purpose). No global state; every stream is owned by its user.

/// SplitMix64 generator (Steele, Lea, Flood 2014). 64-bit state, full period.
#[derive(Clone, Debug)]
pub struct Rng(u64);

/// Purposes: each gets its own independent stream so that methods see the same layouts, goals and
/// noise sequences step for step (paired comparison).
pub mod purpose {
    pub const PROTOTYPES: u64 = 1;
    pub const LAYOUT: u64 = 2;
    pub const NOISE: u64 = 3;
    pub const DETECTOR: u64 = 4;
    pub const POLICY: u64 = 5;
    pub const LEARNER: u64 = 6;
    pub const ATTACK: u64 = 7;
    pub const STREAM: u64 = 8;
    pub const SHIFT: u64 = 9;
}

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }

    /// Stream for a key tuple, e.g. `[exp, seed, episode, purpose]`.
    pub fn derive(keys: &[u64]) -> Self {
        let mut s = 0x243F_6A88_85A3_08D3u64;
        for &k in keys {
            s = mix(s ^ mix(k.wrapping_add(0x9E37_79B9_7F4A_7C15)));
        }
        Rng(s)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix(self.0)
    }

    /// Uniform in [0, 1).
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.f64()
    }

    /// Uniform integer in [0, n).
    pub fn below(&mut self, n: usize) -> usize {
        (((self.next_u64() >> 32) * n as u64) >> 32) as usize
    }

    /// Standard normal (Box-Muller, no caching: exactly two uniforms per call, so draw counts per
    /// step are fixed and streams stay aligned across methods).
    pub fn normal(&mut self) -> f64 {
        let u1 = self.f64().max(1e-300);
        let u2 = self.f64();
        (-2.0 * u1.ln()).sqrt() * (core::f64::consts::TAU * u2).cos()
    }
}
