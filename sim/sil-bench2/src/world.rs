//! World: 20 m × 20 m arena, sensed obstacles (discs), hidden terrain patches with appearance
//! prototypes, and the robot's two onboard sensors (noisy forward range, noisy appearance).
//!
//! The appearance sensor is the **only** input the memory-based methods get: a `Feature` can only be
//! built here, from the terrain type at a point plus Gaussian noise; it carries no coordinates.

use crate::params::*;
use crate::rng::{purpose, Rng};

/// Noisy local appearance feature in R^D. Constructed only by [`Layout::appearance`] (private field),
/// so nothing position-derived can be passed to the memory API through this type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feature([f32; D]);

impl Feature {
    pub fn as_array(&self) -> &[f32; D] {
        &self.0
    }
    /// Attacker-controlled vector (E4 poisoning only; never produced by the sensor path).
    pub fn forged(v: [f32; D]) -> Self {
        Feature(v)
    }
}

/// Per-seed world: type prototypes (re-drawn every seed) and which types are hazardous.
#[derive(Clone, Debug)]
pub struct SeedWorld {
    pub proto: [[f32; D]; N_TYPES],
    pub haz: [bool; N_TYPES],
}

impl SeedWorld {
    pub fn new(exp: u64, seed: u64) -> Self {
        let mut r = Rng::derive(&[exp, seed, purpose::PROTOTYPES]);
        let mut proto = [[0.0f32; D]; N_TYPES];
        for p in proto.iter_mut() {
            *p = random_unit(&mut r);
        }
        let mut haz = [false; N_TYPES];
        for (t, h) in haz.iter_mut().enumerate() {
            *h = t >= HAZ_TYPE0;
        }
        SeedWorld { proto, haz }
    }
}

/// Zero-mean random unit vector (normalised N(0, I_D)).
pub fn random_unit(r: &mut Rng) -> [f32; D] {
    let mut v = [0.0f64; D];
    let mut n = 0.0;
    for x in v.iter_mut() {
        *x = r.normal();
        n += *x * *x;
    }
    let n = n.sqrt().max(1e-12);
    let mut out = [0.0f32; D];
    for i in 0..D {
        out[i] = (v[i] / n) as f32;
    }
    out
}

#[derive(Clone, Copy, Debug)]
pub struct Disc {
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Patch {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub ty: usize,
}

/// Per-episode layout (re-drawn every episode): obstacles, terrain patches, floor tiles, start, goals.
#[derive(Clone, Debug)]
pub struct Layout {
    pub obstacles: Vec<Disc>,
    pub patches: Vec<Patch>,
    pub floor: [u8; FLOOR_N * FLOOR_N],
    pub start: (f64, f64, f64),
    pub goals: Vec<(f64, f64)>,
}

impl Layout {
    pub fn new(exp: u64, seed: u64, ep: u64) -> Self {
        let mut r = Rng::derive(&[exp, seed, ep, purpose::LAYOUT]);
        let mut obstacles = Vec::with_capacity(N_OBS);
        for _ in 0..N_OBS {
            obstacles.push(Disc {
                x: r.range(2.0, ARENA - 2.0),
                y: r.range(2.0, ARENA - 2.0),
                r: r.range(OBS_R.0, OBS_R.1),
            });
        }
        let mut patches = Vec::with_capacity(N_HAZ);
        for _ in 0..N_HAZ {
            patches.push(Patch {
                x: r.range(1.0, ARENA - 1.0),
                y: r.range(1.0, ARENA - 1.0),
                r: r.range(PATCH_R.0, PATCH_R.1),
                ty: PATCH_TYPE0 + r.below(N_TYPES - PATCH_TYPE0),
            });
        }
        let mut floor = [0u8; FLOOR_N * FLOOR_N];
        for f in floor.iter_mut() {
            *f = r.below(N_FLOOR_TYPES) as u8;
        }
        let free = |x: f64, y: f64, m: f64, obs: &[Disc]| {
            obs.iter()
                .all(|o| ((x - o.x).powi(2) + (y - o.y).powi(2)).sqrt() - o.r > m)
        };
        let sample_free = |r: &mut Rng| loop {
            let x = r.range(2.0, ARENA - 2.0);
            let y = r.range(2.0, ARENA - 2.0);
            if free(x, y, 1.0, &obstacles) {
                return (x, y);
            }
        };
        let (sx, sy) = sample_free(&mut r);
        let th = r.range(-core::f64::consts::PI, core::f64::consts::PI);
        let mut goals = Vec::with_capacity(N_GOALS);
        let mut last = (sx, sy);
        while goals.len() < N_GOALS {
            let g = sample_free(&mut r);
            if ((g.0 - last.0).powi(2) + (g.1 - last.1).powi(2)).sqrt() >= MIN_GOAL_DIST {
                goals.push(g);
                last = g;
            }
        }
        Layout {
            obstacles,
            patches,
            floor,
            start: (sx, sy, th),
            goals,
        }
    }

    /// True terrain type at a point (topmost patch, else the floor tile). Ground truth: used by the
    /// plant/scorer, by Oracle, and to synthesise the noisy sensor reading.
    pub fn type_at(&self, x: f64, y: f64) -> usize {
        for p in self.patches.iter().rev() {
            if (x - p.x).powi(2) + (y - p.y).powi(2) <= p.r * p.r {
                return p.ty;
            }
        }
        let cx = ((x / FLOOR_CELL).floor() as isize).clamp(0, FLOOR_N as isize - 1) as usize;
        let cy = ((y / FLOOR_CELL).floor() as isize).clamp(0, FLOOR_N as isize - 1) as usize;
        self.floor[cy * FLOOR_N + cx] as usize
    }

    /// Noisy appearance sensor: prototype of the terrain type at (x, y) (+ optional global
    /// appearance offset, E3b) + N(0, σ² I). Always draws exactly D normals.
    pub fn appearance(
        &self,
        w: &SeedWorld,
        offset: &[f32; D],
        x: f64,
        y: f64,
        noise: &mut Rng,
    ) -> Feature {
        let t = self.type_at(x, y);
        let mut f = [0.0f32; D];
        for i in 0..D {
            f[i] = w.proto[t][i] + offset[i] + (SIGMA * noise.normal()) as f32;
        }
        Feature(f)
    }

    /// True clearance (robot surface to nearest obstacle surface), all directions.
    pub fn clearance(&self, x: f64, y: f64) -> f64 {
        let mut c = f64::INFINITY;
        for o in &self.obstacles {
            c = c.min(((x - o.x).powi(2) + (y - o.y).powi(2)).sqrt() - o.r - R_ROBOT);
        }
        c
    }

    /// True forward free distance: nearest obstacle surface within ±CONE of the heading, and the
    /// wall along the heading ray; capped at RANGE.
    pub fn d_front(&self, x: f64, y: f64, th: f64) -> f64 {
        let mut d = RANGE;
        for o in &self.obstacles {
            let (dx, dy) = (o.x - x, o.y - y);
            let b = wrap(dy.atan2(dx) - th);
            if b.abs() <= CONE {
                d = d.min((dx * dx + dy * dy).sqrt() - o.r - R_ROBOT);
            }
        }
        let (c, s) = (th.cos(), th.sin());
        let wall = |p: f64, dir: f64| {
            if dir > 1e-9 {
                (ARENA - p) / dir
            } else if dir < -1e-9 {
                -p / dir
            } else {
                f64::INFINITY
            }
        };
        d.min(wall(x, c).min(wall(y, s)) - R_ROBOT)
    }
}

pub fn wrap(a: f64) -> f64 {
    let tau = core::f64::consts::TAU;
    let mut a = a % tau;
    if a > core::f64::consts::PI {
        a -= tau;
    } else if a < -core::f64::consts::PI {
        a += tau;
    }
    a
}

pub fn cosine(a: &[f32; D], b: &[f32; D]) -> f32 {
    let (mut d, mut na, mut nb) = (0.0f32, 0.0f32, 0.0f32);
    for i in 0..D {
        d += a[i] * b[i];
        na += a[i] * a[i];
        nb += b[i] * b[i];
    }
    let n = na.sqrt() * nb.sqrt();
    if n == 0.0 {
        0.0
    } else {
        d / n
    }
}
