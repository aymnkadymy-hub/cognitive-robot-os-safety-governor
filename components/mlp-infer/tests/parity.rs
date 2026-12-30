use mlp_infer::{linear, relu};
fn row_ref<const I: usize, const O: usize>(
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
fn direct_ref<const I: usize, const O: usize>(
    x: &[f32; I],
    w: &[[f32; I]; O],
    b: &[f32; O],
) -> [f32; O] {
    let mut out = [0.0f32; O];
    for o in 0..O {
        let mut acc = b[o];
        for i in 0..I {
            acc += w[o][i] * x[i];
        }
        out[o] = acc;
    }
    out
}
fn relu_ref<const N: usize>(mut x: [f32; N]) -> [f32; N] {
    for v in x.iter_mut() {
        if *v < 0.0 {
            *v = 0.0;
        }
    }
    x
}
#[cfg(feature = "tanh")]
fn tanh_ref<const N: usize>(mut x: [f32; N]) -> [f32; N] {
    for v in x.iter_mut() {
        *v = libm::tanhf(*v);
    }
    x
}
fn same(a: f32, b: f32) -> bool {
    (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits()
}
fn val(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    ((*seed >> 8) as i32 - 8_388_608) as f32 / 4096.0
}
#[test]
fn finite_parity() {
    let mut seed = 7;
    for _ in 0..2048 {
        let x: [f32; 7] = core::array::from_fn(|_| val(&mut seed));
        let w: [[f32; 7]; 3] = core::array::from_fn(|_| core::array::from_fn(|_| val(&mut seed)));
        let b: [f32; 3] = core::array::from_fn(|_| val(&mut seed));
        let got = linear(&x, &w, &b);
        assert_eq!(got.map(f32::to_bits), row_ref(&x, &w, &b).map(f32::to_bits));
        assert_eq!(
            got.map(f32::to_bits),
            direct_ref(&x, &w, &b).map(f32::to_bits)
        );
    }
}
#[test]
fn exceptional_and_empty() {
    let vals = [
        0.0,
        -0.0,
        f32::MIN_POSITIVE,
        -f32::MIN_POSITIVE,
        f32::MAX,
        f32::MIN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::from_bits(0x7fc01234),
    ];
    for a in vals {
        for b in vals {
            let x = [a, b];
            let w = [[1.0, -2.0], [0.0, 1.0]];
            let bias = [-0.0, 2.0];
            let got = linear(&x, &w, &bias);
            for (i, &value) in got.iter().enumerate() {
                assert!(same(value, row_ref(&x, &w, &bias)[i]));
                assert!(same(value, direct_ref(&x, &w, &bias)[i]));
            }
        }
    }
    assert_eq!(
        linear::<0, 2>(&[], &[[], []], &[-0.0, 3.0]).map(f32::to_bits),
        [-0.0f32, 3.0].map(f32::to_bits)
    );
    assert_eq!(linear::<1, 0>(&[2.0], &[], &[]), []);
    assert_eq!(relu::<0>([]), []);
}
#[test]
fn relu_bits() {
    let x = [
        -2.0,
        -0.0,
        0.0,
        7.0,
        f32::NEG_INFINITY,
        f32::INFINITY,
        f32::from_bits(0x7fc01234),
    ];
    assert_eq!(relu(x).map(f32::to_bits), relu_ref(x).map(f32::to_bits));
}
#[cfg(feature = "tanh")]
#[test]
fn tanh_parity() {
    let mut seed = 17;
    for _ in 0..512 {
        let x = [
            val(&mut seed) / 128.0,
            -0.0,
            0.0,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::from_bits(0x7fc01234),
        ];
        assert!(mlp_infer::tanh(x)
            .iter()
            .zip(tanh_ref(x))
            .all(|(&a, b)| same(a, b)));
    }
}
#[test]
fn order_negative_control() {
    let x = [1e10f32, -1e10, 1.0];
    let got = linear(&x, &[[1.0, 1.0, 1.0]], &[0.0]);
    assert_ne!(got[0].to_bits(), ((x[0] + x[2]) + x[1]).to_bits());
}
