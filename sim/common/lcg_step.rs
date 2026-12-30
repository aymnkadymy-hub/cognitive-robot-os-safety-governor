//! Exact historical wrapping-u64 state step, shared by the existing local callers.
//! It does not choose seeds, change stream ownership, scale outputs, or perform I/O.

#[inline]
pub(crate) const fn advance(state: u64) -> u64 {
    state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407)
}

#[cfg(test)]
mod tests {
    use super::advance;

    // Independent widened arithmetic oracle: reduction modulo 2^64.
    fn wide_reference(state: u64) -> u64 {
        ((state as u128 * 6364136223846793005u128 + 1442695040888963407u128) & u64::MAX as u128)
            as u64
    }

    #[test]
    fn known_vectors_and_wrapping() {
        let known: [(u64, [u64; 4]); 5] = [
            (
                0,
                [
                    0x14057b7ef767814f,
                    0x1a08ee1184ba6d32,
                    0x9af678222e728119,
                    0x66b61ae97f2099b4,
                ],
            ),
            (
                1,
                [
                    0x6c576fac43fd007c,
                    0x826886b3864a1b1b,
                    0xa5fae1992097aa0e,
                    0x620355cd119357c5,
                ],
            ),
            (
                u64::MAX,
                [
                    0xbbb38751aad20222,
                    0xb1a9556f832abf49,
                    0x8ff20eab3c4d5824,
                    0x6b68e005ecaddba3,
                ],
            ),
            (
                1 << 63,
                [
                    0x94057b7ef767814f,
                    0x9a08ee1184ba6d32,
                    0x1af678222e728119,
                    0xe6b61ae97f2099b4,
                ],
            ),
            (
                0x123456789abcdef0,
                [
                    0xa1e095c2dee3c17f,
                    0x1b07e2a7755985a2,
                    0x4c842c66e0b95cc9,
                    0x1c7e09d41a0187a4,
                ],
            ),
        ];
        for (seed, vector) in known {
            let mut state = seed;
            for expected in vector {
                state = advance(state);
                assert_eq!(state, expected);
            }
        }
    }

    #[test]
    fn many_steps_match_independent_widened_oracle() {
        for seed in [0, 1, u64::MAX, 1 << 63, 0x123456789abcdef0] {
            let (mut observed, mut expected) = (seed, seed);
            for _ in 0..10000 {
                observed = advance(observed);
                expected = wide_reference(expected);
                assert_eq!(observed, expected);
            }
        }
    }

    // The callers retain exactly these scaling forms; compare bit patterns rather
    // than approximate float equality. This is generic arithmetic only.
    #[test]
    fn bitwise_scaling_and_modulo_forms_unchanged() {
        for seed in [0, 1, u64::MAX, 0x123456789abcdef0] {
            let (mut observed, mut expected) = (seed, seed);
            for n in [0usize, 1, 2, 3, 17, 1024, usize::MAX]
                .into_iter()
                .cycle()
                .take(4096)
            {
                observed = advance(observed);
                expected = wide_reference(expected);
                let a24 = ((observed >> 40) as f32) / ((1u64 << 24) as f32);
                let b24 = ((expected >> 40) as f32) / ((1u64 << 24) as f32);
                let a31 = ((observed >> 33) as f32) / (1u64 << 31) as f32;
                let b31 = ((expected >> 33) as f32) / (1u64 << 31) as f32;
                assert_eq!(a24.to_bits(), b24.to_bits());
                assert_eq!(a31.to_bits(), b31.to_bits());
                assert_eq!(
                    ((observed >> 33) as usize) % n.max(1),
                    ((expected >> 33) as usize) % n.max(1)
                );
            }
        }
    }
}
