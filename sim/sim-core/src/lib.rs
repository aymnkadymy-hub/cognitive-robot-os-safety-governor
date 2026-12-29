//! # sim-core — Shared Deterministic SiL PRNG & Determinism Audit Helpers
//!
//! Centralizes the PCG/Knuth 64-bit linear congruential generator (`6364136223846793005`,
//! `1442695040888963407`) duplicated across SiL suites, preserving bit-identical sequences for both
//! 24-bit mantissa (`>> 40`) and 31-bit (`>> 33`) float projections.

/// Deterministic 64-bit linear congruential generator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lcg(pub u64);

impl Lcg {
    pub const fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub const fn seeded_golden(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(1))
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }

    /// Unit float in `[0, 1)` using top 24 bits (`>> 40`) — matches `sil-eval`, `sil-experiments`,
    /// `sil-stress`, `sil-campaign`, and `sil-adversarial`.
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u64 << 24) as f32)
    }

    /// Unit float in `[0, 1)` using top 31 bits (`>> 33`) — matches `sil-coverage`,
    /// `sil-generalize`, and `sil-nav-guarded`.
    #[inline]
    pub fn next_f32_31(&mut self) -> f32 {
        ((self.next_u64() >> 33) as f32) / ((1u64 << 31) as f32)
    }

    /// Uniform sample in `[a, b)` using 24-bit unit projection.
    #[inline]
    pub fn span(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next_f32()
    }

    /// Uniform index in `0..n` using top 31 bits (`>> 33`).
    #[inline]
    pub fn idx(&mut self, n: usize) -> usize {
        ((self.next_u64() >> 33) as usize) % n.max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_sequence_matches_legacy_inline_rng_bit_for_bit() {
        let mut a = Lcg::seeded_golden(1);
        let mut raw = 1u64.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(1);
        for _ in 0..32 {
            raw = raw
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let expected = ((raw >> 40) as f32) / ((1u64 << 24) as f32);
            assert_eq!(a.next_f32().to_bits(), expected.to_bits());
        }
    }
}
