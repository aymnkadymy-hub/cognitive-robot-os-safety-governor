//! Shared arithmetic from the existing owner-owned MLP helpers.
//! No model loading or hardware logic.
#![no_std]
#![forbid(unsafe_code)]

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

#[inline]
pub fn relu<const N: usize>(mut x: [f32; N]) -> [f32; N] {
    for v in x.iter_mut() {
        if *v < 0.0 {
            *v = 0.0;
        }
    }
    x
}

#[cfg(feature = "tanh")]
#[inline]
pub fn tanh<const N: usize>(mut x: [f32; N]) -> [f32; N] {
    for v in x.iter_mut() {
        *v = libm::tanhf(*v);
    }
    x
}
