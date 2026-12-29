//! # mlp-infer — Shared `no_std` Dense MLP Primitives
//!
//! Eliminates copy-pasted dense layer and activation loops across policy crates while preserving
//! bit-identical `f32` accumulation order, zero heap allocation, and `#![forbid(unsafe_code)]`.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use libm::tanhf;

/// Dense linear layer `out[o] = b[o] + Σ_i w[o][i] * x[i]`.
#[inline]
pub fn linear<const I: usize, const O: usize>(
    x: &[f32; I],
    w: &[[f32; I]; O],
    b: &[f32; O],
) -> [f32; O] {
    let mut out = [0.0f32; O];
    for o in 0..O {
        let row = &w[o];
        let mut acc = b[o];
        for i in 0..I {
            acc += row[i] * x[i];
        }
        out[o] = acc;
    }
    out
}

/// Dense linear layer reading little-endian IEEE-754 `f32` weights and biases directly from
/// static binary slices (`include_bytes!`), avoiding huge generated `.rs` literal arrays.
#[inline]
pub fn linear_le_bytes<const I: usize, const O: usize>(
    x: &[f32; I],
    w_bytes: &[u8],
    b_bytes: &[u8],
) -> [f32; O] {
    assert_eq!(w_bytes.len(), O * I * 4);
    assert_eq!(b_bytes.len(), O * 4);
    let mut out = [0.0f32; O];
    for (o, out_slot) in out.iter_mut().enumerate() {
        let b_off = o * 4;
        let mut acc = f32::from_le_bytes([
            b_bytes[b_off],
            b_bytes[b_off + 1],
            b_bytes[b_off + 2],
            b_bytes[b_off + 3],
        ]);
        let row_off = o * I * 4;
        for (i, &xi) in x.iter().enumerate() {
            let p = row_off + i * 4;
            let wij =
                f32::from_le_bytes([w_bytes[p], w_bytes[p + 1], w_bytes[p + 2], w_bytes[p + 3]]);
            acc += wij * xi;
        }
        *out_slot = acc;
    }
    out
}

/// Element-wise ReLU activation.
#[inline]
pub fn relu<const N: usize>(mut x: [f32; N]) -> [f32; N] {
    for v in &mut x {
        if *v < 0.0 {
            *v = 0.0;
        }
    }
    x
}

/// Element-wise `libm::tanhf` activation.
#[inline]
pub fn tanh_act<const N: usize>(mut x: [f32; N]) -> [f32; N] {
    for v in &mut x {
        *v = tanhf(*v);
    }
    x
}

/// Fail-closed clamp to normalized action space `[-1.0, 1.0]` (`NaN` -> `0.0`).
#[inline]
pub fn clamp_unit<const N: usize>(mut x: [f32; N]) -> [f32; N] {
    for v in &mut x {
        *v = if v.is_nan() { 0.0 } else { v.clamp(-1.0, 1.0) };
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_and_linear_le_bytes_match_bit_for_bit() {
        let w: [[f32; 3]; 2] = [[0.5, -1.25, 2.0], [-0.75, 0.25, 1.5]];
        let b: [f32; 2] = [0.1, -0.2];
        let x: [f32; 3] = [1.2, -0.4, 0.8];

        let mut wb = [0u8; 2 * 3 * 4];
        let mut p = 0;
        for row in &w {
            for &v in row {
                wb[p..p + 4].copy_from_slice(&v.to_le_bytes());
                p += 4;
            }
        }
        let mut bb = [0u8; 2 * 4];
        bb[0..4].copy_from_slice(&b[0].to_le_bytes());
        bb[4..8].copy_from_slice(&b[1].to_le_bytes());

        let y_const = linear(&x, &w, &b);
        let y_bytes = linear_le_bytes::<3, 2>(&x, &wb, &bb);
        assert_eq!(y_const[0].to_bits(), y_bytes[0].to_bits());
        assert_eq!(y_const[1].to_bits(), y_bytes[1].to_bits());
    }

    #[test]
    fn activations_and_clamp_handle_bounds_and_nan() {
        assert_eq!(relu([-1.5, 0.0, 2.2]), [0.0, 0.0, 2.2]);
        let t = tanh_act([0.0, 10.0, -10.0]);
        assert_eq!(t[0], 0.0);
        assert!(t[1] > 0.999 && t[2] < -0.999);
        assert_eq!(
            clamp_unit([2.5, -3.0, f32::NAN, 0.4]),
            [1.0, -1.0, 0.0, 0.4]
        );
    }
}
