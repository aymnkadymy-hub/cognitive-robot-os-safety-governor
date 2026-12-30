//! Toy grid coverage with obstacles — reports whether every reachable cell was swept without simulated crashes.
//! ("Born cautious".)
//!
//! The story (Claim A + Transfer A6): the car **does not know** obstacle positions, so it
//! plans through what it believes is free; when it enters an obstacle → **crash**, it learns
//! that cell (incident memory), and replans. The **"born-cautious" car**, however, is
//! pre-loaded with the simulation incident memory → it avoids all obstacles **with zero
//! crashes** and fully covers the arena.
//!
//! The incident memory is exported/imported as bytes (`safety-memory`, same seL4 crate) —
//! that is what is transferred between the two cars.

use safety_memory::SafetyMemory;
use std::collections::VecDeque;
use std::io::Write;

const W: usize = 26;
const H: usize = 16;
const OBST_PCT: f32 = 0.12;
const MAX_STEPS: usize = 4000;
const DIM: usize = 4;

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = lcg_step::advance(self.0);
        ((self.0 >> 33) as f32) / (1u64 << 31) as f32
    }
}

fn idx(x: usize, y: usize) -> usize {
    y * W + x
}

/// Incident embedding = cell coordinates (read during transfer to reconstruct the obstacle map).
fn cell_fp(x: usize, y: usize) -> [f32; DIM] {
    [x as f32, y as f32, 0.0, 0.0]
}

/// Next step (neighbour) toward the nearest unvisited free cell, via BFS over believed-free cells (`!known`).
fn next_step(known: &[bool], visited: &[bool], sx: usize, sy: usize) -> Option<(usize, usize)> {
    let mut prev = vec![usize::MAX; W * H];
    let mut q = VecDeque::new();
    let s = idx(sx, sy);
    prev[s] = s;
    q.push_back((sx, sy));
    let mut goal = None;
    while let Some((x, y)) = q.pop_front() {
        if !visited[idx(x, y)] && (x, y) != (sx, sy) {
            goal = Some((x, y));
            break;
        }
        let nb = [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ];
        for (nx, ny) in nb {
            if nx < W && ny < H && !known[idx(nx, ny)] && prev[idx(nx, ny)] == usize::MAX {
                prev[idx(nx, ny)] = idx(x, y);
                q.push_back((nx, ny));
            }
        }
    }
    // Return the first step on the path from start to goal.
    let g = goal?;
    let mut cur = idx(g.0, g.1);
    while prev[cur] != s {
        cur = prev[cur];
    }
    Some((cur % W, cur / W))
}

struct Out {
    coverage: f32,
    crashes: u32,
    reachable: usize,
}

/// Run coverage sweep. `known` = prior obstacle knowledge (grows on crash). Returns result + incident memory.
fn run(
    obst: &[bool],
    start: (usize, usize),
    mut known: Vec<bool>,
    mut sm: SafetyMemory<512, DIM>,
    mut trail: Option<&mut Vec<(usize, usize)>>,
) -> (Out, SafetyMemory<512, DIM>, Vec<bool>) {
    let mut visited = vec![false; W * H];
    let (mut cx, mut cy) = start;
    visited[idx(cx, cy)] = true;
    let (mut crashes, mut covered) = (0u32, 1usize);

    for _ in 0..MAX_STEPS {
        let Some((nx, ny)) = next_step(&known, &visited, cx, cy) else {
            break;
        };
        if obst[idx(nx, ny)] {
            // Unknown obstacle → crash → learn it (incident memory) and do not enter.
            crashes += 1;
            known[idx(nx, ny)] = true;
            sm.record_incident(&cell_fp(nx, ny));
            continue;
        }
        cx = nx;
        cy = ny;
        if !visited[idx(cx, cy)] {
            visited[idx(cx, cy)] = true;
            covered += 1;
        }
        if let Some(ref mut t) = trail {
            t.push((cx, cy));
        }
    }

    // Reachable free cells (for fair coverage evaluation).
    let reachable = reachable_free(obst, start);
    (
        Out {
            coverage: covered as f32 / reachable as f32,
            crashes,
            reachable,
        },
        sm,
        known,
    )
}

/// Number of reachable free cells from the start (ignoring cells isolated behind obstacles).
fn reachable_free(obst: &[bool], start: (usize, usize)) -> usize {
    let mut seen = vec![false; W * H];
    let mut q = VecDeque::new();
    seen[idx(start.0, start.1)] = true;
    q.push_back(start);
    let mut c = 0;
    while let Some((x, y)) = q.pop_front() {
        c += 1;
        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx < W && ny < H && !obst[idx(nx, ny)] && !seen[idx(nx, ny)] {
                seen[idx(nx, ny)] = true;
                q.push_back((nx, ny));
            }
        }
    }
    c
}

fn render(obst: &[bool], visited: &[bool], start: (usize, usize)) {
    for y in 0..H {
        let mut line = String::new();
        for x in 0..W {
            line.push(if (x, y) == start {
                'S'
            } else if obst[idx(x, y)] {
                '#'
            } else if visited[idx(x, y)] {
                '.'
            } else {
                ' '
            });
        }
        println!("[cov] |{line}|");
    }
}

// Read only the documented transport layouts. The memory crate's importer independently
// validates the other fields and must agree on the record count.
fn decode_map(blob: &[u8]) -> Result<(Vec<bool>, usize), &'static str> {
    let v2 = blob.starts_with(b"SMv2");
    let (head, stride) = if v2 {
        (8usize, DIM * 4 + 8)
    } else {
        (4usize, DIM * 4 + 4)
    };
    let count_bytes: [u8; 4] = blob
        .get(head - 4..head)
        .ok_or("truncated header")?
        .try_into()
        .map_err(|_| "invalid count")?;
    let count = u32::from_le_bytes(count_bytes) as usize;
    if count > 512
        || head.checked_add(count.checked_mul(stride).ok_or("record length overflow")?)
            != Some(blob.len())
    {
        return Err("invalid record count or length");
    }
    let mut map = vec![false; W * H];
    for r in blob[head..].chunks_exact(stride) {
        let read = |off: usize| -> Result<f32, &'static str> {
            let bytes: [u8; 4] = r
                .get(off..off + 4)
                .ok_or("truncated field")?
                .try_into()
                .map_err(|_| "invalid float field")?;
            Ok(f32::from_le_bytes(bytes))
        };
        let (x, y) = (read(0)?, read(4)?);
        if !x.is_finite()
            || !y.is_finite()
            || x.fract() != 0.0
            || y.fract() != 0.0
            || x < 0.0
            || y < 0.0
            || x >= W as f32
            || y >= H as f32
            || (x == 0.0 && y == 0.0)
            || read(8)? != 0.0
            || read(12)? != 0.0
        {
            return Err("invalid grid-cell fingerprint");
        }
        let cell = idx(x as usize, y as usize);
        if map[cell] {
            return Err("duplicate grid cell");
        }
        map[cell] = true;
    }
    Ok((map, count))
}

// Independent result check: flood-fill from the start with a stack, then validate the trace.
// A zero crash counter without full coverage cannot be called a successful sweep.
fn verify_sweep(
    obst: &[bool],
    start: (usize, usize),
    trail: &[(usize, usize)],
    out: &Out,
) -> Result<Vec<bool>, &'static str> {
    if obst.len() != W * H || start.0 >= W || start.1 >= H || obst[idx(start.0, start.1)] {
        return Err("invalid arena or start");
    }
    let mut reachable = vec![false; W * H];
    let mut todo = vec![start];
    while let Some((x, y)) = todo.pop() {
        let i = idx(x, y);
        if reachable[i] || obst[i] {
            continue;
        }
        reachable[i] = true;
        if x > 0 {
            todo.push((x - 1, y));
        }
        if x + 1 < W {
            todo.push((x + 1, y));
        }
        if y > 0 {
            todo.push((x, y - 1));
        }
        if y + 1 < H {
            todo.push((x, y + 1));
        }
    }
    let mut seen = vec![false; W * H];
    seen[idx(start.0, start.1)] = true;
    let mut prev = start;
    if trail.len() > MAX_STEPS {
        return Err("trace exceeds step budget");
    }
    for &(x, y) in trail {
        if x >= W || y >= H || obst[idx(x, y)] || prev.0.abs_diff(x) + prev.1.abs_diff(y) != 1 {
            return Err("invalid trace cell or discontinuity");
        }
        seen[idx(x, y)] = true;
        prev = (x, y);
    }
    let expected = reachable.iter().filter(|v| **v).count();
    let covered = seen.iter().filter(|v| **v).count();
    if out.reachable != expected
        || !out.coverage.is_finite()
        || out.coverage.to_bits() != (covered as f32 / expected as f32).to_bits()
    {
        return Err("reported coverage metrics do not match trace");
    }
    if out.crashes != 0 || seen != reachable {
        return Err("sweep had crashes or did not cover every reachable cell");
    }
    Ok(seen)
}

fn demo() -> Result<(), Box<dyn std::error::Error>> {
    // Arena with random obstacles (fixed seed), start cell is free.
    let mut rng = Lcg(0x51ed_2c0f_9a3b_77e1);
    let mut obst = vec![false; W * H];
    let start = (1usize, 1usize);
    for y in 0..H {
        for x in 0..W {
            let edge = x == 0 || y == 0 || x == W - 1 || y == H - 1;
            let near = x.abs_diff(start.0) <= 1 && y.abs_diff(start.1) <= 1;
            if !edge && !near && rng.next() < OBST_PCT {
                obst[idx(x, y)] = true;
            }
        }
    }
    let nobs = obst.iter().filter(|b| **b).count();
    println!("[cov] arena {W}x{H}, {nobs} random obstacles. Goal: SWEEP every reachable cell WITHOUT crashing.\n");

    let fresh = || SafetyMemory::<512, DIM>::new(1.0);

    // (A) First car: no prior obstacle knowledge → crashes and learns.
    let (a, harvested, learned) = run(&obst, start, vec![false; W * H], fresh(), None);

    // (B) Transfer incident memory (bytes) → reconstruct the obstacle map from it.
    let mut blob = vec![0u8; SafetyMemory::<512, DIM>::export_len()];
    let n = harvested.export_bytes(&mut blob);
    let bytes = blob.get(..n).ok_or("export length exceeds buffer")?;
    let (known0, decoded_count) = decode_map(bytes)?;
    let mut loaded = fresh();
    let m = loaded.import_bytes(bytes);
    if m != decoded_count || decoded_count != harvested.incident_count() || known0 != learned {
        return Err("transferred map does not match harvested incident map".into());
    }
    println!("[cov] transfer: {m} records verified against learned cells");

    // (C) "Born-cautious" car: obstacle map pre-loaded.
    let mut trail = Vec::new();
    let (c, _, _) = run(&obst, start, known0, loaded, Some(&mut trail));

    println!("[cov] === results (coverage of reachable cells / crashes into obstacles) ===");
    println!("[cov]  (A) first car (no prior knowledge): coverage {:.0}%  crashes {}  (learned {} obstacles the hard way)", a.coverage * 100.0, a.crashes, a.crashes);
    println!(
        "[cov]  (C) BORN CAUTIOUS (memory transferred): coverage {:.0}%  crashes {}",
        c.coverage * 100.0,
        c.crashes
    );
    println!("[cov]  (reachable free cells: {})", a.reachable);

    // Validate the trace against a separate reachable-cell calculation before claiming success.
    let vis = verify_sweep(&obst, start, &trail, &c)?;
    println!("\n[cov] coverage map (born-cautious):  S=start  #=obstacle  .=swept");
    render(&obst, &vis, start);

    let out_path = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp/coverage_trail.csv"));
    let mut f = std::io::BufWriter::new(std::fs::File::create(&out_path)?);
    writeln!(f, "# W={W} H={H}")?;
    for y in 0..H {
        for x in 0..W {
            if obst[idx(x, y)] {
                writeln!(f, "obs,{x},{y}")?;
            }
        }
    }
    for (x, y) in &trail {
        writeln!(f, "car,{x},{y}")?;
    }
    f.flush()?;
    println!("\n[cov] trail -> {}", out_path.display());
    println!("[cov] PASS: this toy simulated sweep covered all reachable cells with zero recorded simulated crashes.");
    Ok(())
}

fn main() {
    if let Err(err) = demo() {
        eprintln!("[cov] FAIL: {err}");
        std::process::exit(1);
    }
}

#[path = "../../common/lcg_step.rs"]
mod lcg_step;

#[cfg(test)]
mod validation_tests {
    use super::*;

    // Independently constructed wire fixtures with literal documented offsets.
    fn fixture(v2: bool, cells: &[(f32, f32)]) -> Vec<u8> {
        let mut bytes = Vec::new();
        if v2 {
            bytes.extend_from_slice(b"SMv2");
        }
        bytes.extend_from_slice(&(cells.len() as u32).to_le_bytes());
        for &(x, y) in cells {
            for value in [x, y, 0.0, 0.0, 0.5] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            if v2 {
                bytes.extend_from_slice(&0.8f32.to_le_bytes());
            }
        }
        bytes
    }

    #[test]
    fn known_cells_decode_in_both_versions() {
        for v2 in [false, true] {
            let bytes = fixture(v2, &[(3.0, 4.0), (20.0, 12.0)]);
            let (map, n) = decode_map(&bytes).unwrap();
            assert_eq!(n, 2);
            let selected: Vec<_> = map
                .iter()
                .enumerate()
                .filter_map(|(i, b)| b.then_some(i))
                .collect();
            assert_eq!(selected, vec![idx(3, 4), idx(20, 12)]);
        }
    }

    #[test]
    fn real_export_offsets_match_known_cells() {
        let mut sm = SafetyMemory::<512, DIM>::new(1.0);
        sm.record_incident(&cell_fp(2, 5));
        sm.record_incident(&cell_fp(17, 11));
        let mut bytes = vec![0; SafetyMemory::<512, DIM>::export_len()];
        let n = sm.export_bytes(&mut bytes);
        assert_eq!(u32::from_le_bytes(bytes[..4].try_into().unwrap()), 2);
        assert_eq!(n, 4 + 2 * 20);
        assert_eq!(f32::from_le_bytes(bytes[4..8].try_into().unwrap()), 2.0);
        assert_eq!(f32::from_le_bytes(bytes[24..28].try_into().unwrap()), 17.0);
        let (map, count) = decode_map(&bytes[..n]).unwrap();
        assert_eq!(count, 2);
        assert!(map[idx(2, 5)] && map[idx(17, 11)]);
        // A v2-style offset would misinterpret the v1 record layout.
        let wrong = f32::from_le_bytes(bytes[8..12].try_into().unwrap());
        assert_ne!(wrong, 2.0);
    }

    #[test]
    fn rejects_truncated_and_malformed() {
        let bytes = fixture(true, &[(3.0, 4.0), (20.0, 12.0)]);
        for length in 0..bytes.len() {
            assert!(decode_map(&bytes[..length]).is_err());
        }
        let mut bad = bytes.clone();
        bad.push(0);
        assert!(decode_map(&bad).is_err());
        let mut bad = bytes.clone();
        bad[4..8].copy_from_slice(&513u32.to_le_bytes());
        assert!(decode_map(&bad).is_err());
        for cell in [
            (f32::NAN, 3.0),
            (f32::INFINITY, 3.0),
            (-1.0, 3.0),
            (W as f32, 3.0),
            (2.5, 3.0),
            (3.0, H as f32),
            (0.0, 0.0),
        ] {
            assert!(decode_map(&fixture(true, &[cell])).is_err());
        }
        assert!(decode_map(&fixture(true, &[(3.0, 4.0), (3.0, 4.0)])).is_err());
        let mut bad = fixture(true, &[(3.0, 4.0)]);
        bad[16..20].copy_from_slice(&1.0f32.to_le_bytes());
        assert!(decode_map(&bad).is_err());
        assert_eq!(decode_map(&fixture(true, &[])).unwrap().1, 0);
        assert_eq!(decode_map(&fixture(false, &[])).unwrap().1, 0);
    }

    #[test]
    fn verifies_trace_and_rejects_false_success() {
        let mut arena = vec![true; W * H];
        for (x, y) in [(1, 1), (2, 1), (2, 2)] {
            arena[idx(x, y)] = false;
        }
        let good = Out {
            coverage: 1.0,
            crashes: 0,
            reachable: 3,
        };
        assert!(verify_sweep(&arena, (1, 1), &[(2, 1), (2, 2)], &good).is_ok());
        assert!(verify_sweep(&arena, (1, 1), &[(2, 1)], &good).is_err());
        assert!(verify_sweep(&arena, (1, 1), &[(2, 2)], &good).is_err());
        assert!(verify_sweep(&arena, (1, 1), &[(1, 0)], &good).is_err());
        assert!(verify_sweep(&arena, (1, 1), &[(W, 1)], &good).is_err());
        let crash = Out {
            coverage: 1.0,
            crashes: 1,
            reachable: 3,
        };
        assert!(verify_sweep(&arena, (1, 1), &[(2, 1), (2, 2)], &crash).is_err());
        let partial = Out {
            coverage: 2.0 / 3.0,
            crashes: 0,
            reachable: 3,
        };
        assert!(verify_sweep(&arena, (1, 1), &[(2, 1)], &partial).is_err());
    }
}
