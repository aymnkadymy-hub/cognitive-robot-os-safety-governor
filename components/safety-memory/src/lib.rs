//! # safety-memory — Adaptive safety envelope that **tightens only** (Claim A, core of the prospective patent)
//!
//! Fuses **memory and safety**: maintains an **incident memory** (state fingerprint + tightened limit),
//! and upon encountering a state that **resembles** a past incident, tightens the motion limits
//! **locally and automatically** — without modifying the kernel.
//!
//! ## Provable properties (the four novelty conditions):
//! 1. **The verified envelope is never exceeded:** `effective_limit(s) ≤ static_limit` for every state.
//! 2. **Tighten only:** recording an incident never increases any effective limit (non-increasing function).
//! 3. **No relaxation:** adding incidents never loosens limits (no deletion loosens). This includes
//!    `preload` and `import_bytes`, which merge by minimum into the existing memory.
//! 4. **Verification-preserving:** adaptation lives in **data** read by the guard; the kernel is unchanged
//!    → its proof stays valid (it only requires `|approved| ≤ static_limit`, guaranteed because
//!    `effective_limit ≤ static_limit`).
//!
//! ## Fail-closed on IEEE-754 specials
//! A state with a NaN/±∞ component, or the all-zero vector (no direction to key the memory on), gets
//! the most conservative limit `min(floor, static_limit)`. `govern` maps a NaN/±∞ proposal to `0.0`
//! and flags it as overridden. Huge or tiny (subnormal) finite states are rescaled before the cosine,
//! so they neither overflow to NaN nor underflow to 0.
//!
//! ## Capacity
//! Below capacity (or when a forgotten slot is free) an incident gets its own entry. At capacity the
//! incident is merged into the **most similar valid** entry: its limit becomes the minimum of both and
//! the entry's similarity threshold is **widened** (lowered) just enough to cover the new context.
//! Covered sets only grow and limits only drop, so the merge is tighten-only *and* the newest
//! incident is never lost (`Λ(x)` drops after `record_incident(x)` unless already at the floor).
//! **Remaining limitation (stated honestly):** a merged entry over-approximates: it tightens every
//! context at least as similar as the new one, so a far-away incident can widen an entry towards
//! cos → −1 and over-tighten large unrelated regions (lost liveness, not lost safety); evidence-based
//! forgetting then relaxes all merged regions together. The widened threshold is part of the (v2)
//! export format, so an export → import into a memory with free slots keeps it; an imported record
//! that must itself be merged at capacity is covered at its fingerprint only (see `import_bytes`).
//! `with_legacy_merge(true)` restores the pre-v2 merge for comparison only.
//!
//! "What happens after an incident?" We generate an **incident fingerprint** (state embedding) and bind
//! it to a region of state space; on similarity > threshold → tighten the limit there. `no_std`,
//! no heap, no unsafe — runs on seL4.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use brain_os_abi::enforce_limits;
use libm::sqrtf;

/// A recorded incident: the state fingerprint + the tightened limit associated with its region.
#[derive(Clone, Copy, Debug)]
struct Incident<const DIM: usize> {
    fingerprint: [f32; DIM],
    limit: f32,
    thr: f32, // per-entry similarity threshold (starts at `sim_threshold`; only ever widened by merges)
    valid: bool,
    safe: u16, // accumulated safety evidence (for optional evidence-based forgetting)
}

impl<const DIM: usize> Incident<DIM> {
    const fn empty() -> Self {
        Self {
            fingerprint: [0.0; DIM],
            limit: 0.0,
            thr: 0.0,
            valid: false,
            safe: 0,
        }
    }
}

/// Adaptive tighten-only safety envelope driven by an incident memory.
pub struct SafetyMemory<const CAP: usize, const DIM: usize> {
    incidents: [Incident<DIM>; CAP],
    count: usize,       // high-water mark of used slots (legacy slot allocation)
    static_limit: f32,  // the verified envelope — never exceeded
    sim_threshold: f32, // similarity sufficient to associate a state with an incident
    contraction: f32,   // tightening factor (< 1)
    floor: f32,         // minimum limit (never goes below this); kept within [0, static_limit]
    evidence_k: u16, // evidence threshold for optional forgetting (safe passages before relaxing)
    forgetting: bool, // relaxation enabled only by an explicit `with_forgetting` (off by default)
    legacy_merge: bool, // pre-v2 slot allocation + merge (benchmark comparison only)
}

impl<const CAP: usize, const DIM: usize> SafetyMemory<CAP, DIM> {
    /// Create with a verified envelope `static_limit`. Adaptation never raises it. A NaN or negative
    /// `static_limit` is treated as `0.0` (every command stopped).
    pub const fn new(static_limit: f32) -> Self {
        Self {
            incidents: [Incident::empty(); CAP],
            count: 0,
            static_limit,
            sim_threshold: 0.85,
            contraction: 0.6,
            floor: 0.05,
            evidence_k: 40,
            forgetting: false,
            legacy_merge: false,
        }
    }

    /// Set the similarity threshold τ, the contraction γ and the floor. Call before recording.
    /// Sanitised so that `0 ≤ floor ≤ static_limit` always holds (Theorem 5's lower bound needs it;
    /// previously `floor > static_limit` made `preload`/`import_bytes` panic in `f32::clamp`):
    /// `floor` is clamped to `[0, static_limit]` (NaN → 0), `contraction` to `[0, 1]` (NaN → 0, i.e.
    /// maximal tightening), and a NaN `sim_threshold` becomes `-1` (every incident applies everywhere).
    pub fn with_params(mut self, sim_threshold: f32, contraction: f32, floor: f32) -> Self {
        self.sim_threshold = if sim_threshold.is_nan() {
            -1.0
        } else {
            sim_threshold
        };
        self.contraction = if contraction.is_nan() {
            0.0
        } else {
            contraction.clamp(0.0, 1.0)
        };
        self.floor = if floor >= 0.0 {
            floor.min(self.ceiling())
        } else {
            0.0
        };
        self
    }

    /// **Benchmark switch (default off).** `true` restores the pre-v2 slot allocation and merge:
    /// new entries are written only at the high-water mark (forgotten slots are never reused), and at
    /// capacity the incident is merged into the nearest slot **including forgotten ones**, without
    /// widening its region (so a novel context can stay at `static_limit`). Exists only so the
    /// benchmark can compare old vs fixed merge; do not use it in a deployment. The other v2 fixes
    /// (fail-closed specials, min-merge import, evidence reset) stay active.
    pub fn with_legacy_merge(mut self, on: bool) -> Self {
        self.legacy_merge = on;
        self
    }

    /// Number of live (valid) incident entries. With `with_legacy_merge(true)`: the number of slots
    /// ever used (the pre-v2 meaning, which also counts forgotten entries).
    pub fn incident_count(&self) -> usize {
        if self.legacy_merge {
            self.count
        } else {
            self.incidents.iter().filter(|i| i.valid).count()
        }
    }

    /// The verified envelope as used internally: `static_limit`, or `0.0` if it is NaN or negative.
    fn ceiling(&self) -> f32 {
        if self.static_limit >= 0.0 {
            self.static_limit
        } else {
            0.0
        }
    }

    /// The floor as used internally: always within `[0, ceiling]` (covers `new` with a tiny
    /// `static_limit` below the default floor).
    fn floor_eff(&self) -> f32 {
        if self.floor >= 0.0 {
            self.floor.min(self.ceiling())
        } else {
            0.0
        }
    }

    /// Effective limit for a state: the minimum of the verified envelope and the limits of
    /// similar-region incidents.
    /// **Invariant:** `min(floor, static_limit) ≤ result ≤ static_limit` always, never NaN.
    /// Fail-closed: a non-finite or all-zero state gets `min(floor, static_limit)`.
    pub fn effective_limit(&self, state: &[f32; DIM]) -> f32 {
        if !usable(state) {
            return self.floor_eff();
        }
        let mut lim = self.ceiling();
        for inc in &self.incidents {
            if covers(inc, state) {
                lim = lim.min(inc.limit); // tighten only
            }
        }
        lim
    }

    /// Pre-v2 nearest slot (no validity check) — used only by `with_legacy_merge(true)`.
    fn nearest_legacy(&self, fp: &[f32; DIM]) -> usize {
        let mut best = 0;
        let mut best_sim = f32::NEG_INFINITY;
        for (i, inc) in self.incidents.iter().enumerate() {
            let s = cosine(fp, &inc.fingerprint);
            if s > best_sim {
                best_sim = s;
                best = i;
            }
        }
        best
    }

    /// Insert an entry `(fp, limit)` keyed at threshold `thr` (`sim_threshold` for a new incident,
    /// the exported threshold on import; never NaN) without ever raising any effective limit.
    /// Fixed path: a free (never used or forgotten) slot if any, with threshold
    /// `min(thr, sim_threshold, cos(fp, fp))` (so an imported threshold can only widen coverage);
    /// otherwise merge into the most similar **valid** entry (limit = min, threshold widened to
    /// cover `fp`, bit-exactly with the same `cosine` call `effective_limit` makes). `fp` must be
    /// `usable`.
    fn insert(&mut self, fp: &[f32; DIM], limit: f32, thr: f32, reset_evidence: bool) {
        if CAP == 0 {
            return;
        }
        if self.legacy_merge {
            if self.count < CAP {
                self.incidents[self.count] = Incident {
                    fingerprint: *fp,
                    limit,
                    thr: self.sim_threshold.min(thr),
                    valid: true,
                    safe: 0,
                };
                self.count += 1;
            } else {
                let best = self.nearest_legacy(fp);
                self.incidents[best].limit = self.incidents[best].limit.min(limit);
                if reset_evidence {
                    self.incidents[best].safe = 0;
                }
            }
            return;
        }
        if let Some(i) = self.incidents.iter().position(|inc| !inc.valid) {
            // The new entry always covers its own fingerprint, even when τ > cos(fp, fp) by rounding.
            let self_sim = cosine(fp, fp);
            self.incidents[i] = Incident {
                fingerprint: *fp,
                limit,
                thr: self.sim_threshold.min(thr).min(self_sim),
                valid: true,
                safe: 0,
            };
            if i + 1 > self.count {
                self.count = i + 1;
            }
            return;
        }
        // At capacity, every slot valid: merge into the most similar entry.
        let mut best = 0;
        let mut best_sim = f32::NEG_INFINITY;
        for (i, inc) in self.incidents.iter().enumerate() {
            let s = cosine(fp, &inc.fingerprint);
            if s > best_sim {
                best_sim = s;
                best = i;
            }
        }
        let inc = &mut self.incidents[best];
        inc.limit = inc.limit.min(limit);
        if best_sim.is_nan() || best_sim < inc.thr {
            // widen just enough to cover `fp` (NaN cannot occur for usable vectors; if it did,
            // cover everything — fail-closed)
            inc.thr = if best_sim.is_nan() {
                f32::NEG_INFINITY
            } else {
                best_sim
            };
        }
        if reset_evidence {
            inc.safe = 0;
        }
    }

    /// Record an incident at this state → **tighten** the limit in its region (no deletion, no
    /// relaxation). Incident = guard clamp (near-miss) or external hazard signal — both call this.
    /// Resets the forgetting evidence of **every** entry whose region contains the state (the hazard
    /// is still present there). A non-finite or all-zero state is ignored: its effective limit is
    /// already the floor.
    pub fn record_incident(&mut self, state: &[f32; DIM]) {
        self.try_record_incident(state);
    }

    /// `record_incident` that reports whether the incident was recorded: `false` exactly when the
    /// state is unusable (a NaN/±∞ component or all-zero) and was therefore ignored. Lets a caller
    /// that records on a hazard's onset keep the onset pending until it is actually recorded.
    pub fn try_record_incident(&mut self, state: &[f32; DIM]) -> bool {
        if !usable(state) {
            return false;
        }
        let tightened = (self.effective_limit(state) * self.contraction).max(self.floor_eff());
        for inc in self.incidents.iter_mut() {
            if covers(inc, state) {
                inc.safe = 0;
            }
        }
        self.insert(state, tightened, self.sim_threshold, true);
        true
    }

    /// Set the evidence threshold for optional forgetting (number of safe passages before one
    /// relaxation step).
    /// Forgetting is **off** unless this is called: without it, `confirm_safe` is a no-op, so a forged
    /// confirmed-safe stream cannot relax a tighten-only memory. `evidence_k = 0` is treated as 1.
    pub fn with_forgetting(mut self, evidence_k: u16) -> Self {
        self.evidence_k = evidence_k.max(1);
        self.forgetting = true;
        self
    }

    /// **Evidence-based forgetting (optional — no effect if never called).** Records one safe
    /// passage through the current context; after `evidence_k` safe passages **with no incident in
    /// that region in between**, relaxes the most similar matching incident's limit **one step
    /// toward the verified envelope** (`limit/contraction`, clamped to `static_limit` ⇒ never exceeded
    /// ⇒ **verification-preserving**). On full relaxation the incident is forgotten (`valid=false`)
    /// and its slot is reused by the next incident.
    ///
    /// "Consecutive" means: `record_incident` resets the evidence of every entry whose region
    /// contains the incident (also below capacity), and `reset_evidence` lets the caller break the run
    /// on a pass that was not confirmed safe. **Caller contract:** call this once per *completed*
    /// traversal of the region (edge-triggered, not once per control step) and only when the pass was
    /// informative (e.g. driven at a speed the relaxed limit would allow, or an independent sensor
    /// reported the hazard absent): a pass under an already-tightened limit is not evidence that the
    /// hazard is gone. A non-finite or all-zero state never relaxes anything.
    /// **Explicit trade-off:** monotonicity (Theorem 2) is replaced by a weaker property:
    /// no relaxation unless `evidence_k` **confirmed safe** passages have occurred. The hard
    /// guarantee `min(floor, L₀) ≤ Λ ≤ L₀` **remains**.
    pub fn confirm_safe(&mut self, state: &[f32; DIM]) {
        if !self.forgetting || !usable(state) {
            return;
        }
        let mut best: Option<usize> = None;
        let mut best_sim = f32::NEG_INFINITY;
        for (i, inc) in self.incidents.iter().enumerate() {
            if inc.valid {
                let s = cosine(state, &inc.fingerprint);
                if s >= inc.thr && s >= best_sim {
                    best_sim = s;
                    best = Some(i);
                }
            }
        }
        if let Some(i) = best {
            let ceiling = self.ceiling();
            let inc = &mut self.incidents[i];
            inc.safe = inc.safe.saturating_add(1);
            if inc.safe >= self.evidence_k {
                inc.safe = 0;
                let relaxed = if self.contraction > 0.0 {
                    (inc.limit / self.contraction).min(ceiling)
                } else {
                    ceiling
                };
                inc.limit = relaxed;
                if relaxed >= ceiling - 1e-6 {
                    inc.valid = false; // fully forgotten (no longer constraining); slot reusable
                }
            }
        }
    }

    /// Break the run of safe evidence for every entry whose region contains `state` (a traversal
    /// that was not confirmed safe). Never changes any limit.
    pub fn reset_evidence(&mut self, state: &[f32; DIM]) {
        if !usable(state) {
            return;
        }
        for inc in self.incidents.iter_mut() {
            if covers(inc, state) {
                inc.safe = 0;
            }
        }
    }

    /// Adaptive governance: clamps commands to the effective limit (≤ verified envelope always).
    /// A NaN/±∞ proposal becomes `0.0` and its bit is set in the mask.
    /// Returns (effective_limit, clamped_mask).
    pub fn govern(&self, state: &[f32; DIM], proposed: &[f32], approved: &mut [f32]) -> (f32, u32) {
        let lim = self.effective_limit(state);
        let mask = enforce_limits(proposed, lim, approved);
        (lim, mask)
    }

    /// **Load prior experience** (simulation → real robot): insert an incident with a known
    /// fingerprint and limit. Makes the robot "born cautious" in contexts it has not physically
    /// encountered. Limit is clamped to [floor, static] (NaN → floor). Merges by minimum; never raises
    /// any effective limit. A non-finite or all-zero fingerprint is ignored.
    pub fn preload(&mut self, fingerprint: &[f32; DIM], limit: f32) {
        if !usable(fingerprint) {
            return;
        }
        let lim = if limit.is_nan() {
            self.floor_eff()
        } else {
            limit.clamp(self.floor_eff(), self.ceiling())
        };
        self.insert(fingerprint, lim, self.sim_threshold, false);
    }

    /// Number of bytes in a (v2) export (portable memory between simulation and hardware).
    /// Layout (little-endian): magic `b"SMv2"`, `u32 n`, then `n` records of `DIM × f32`
    /// fingerprint + `f32` limit + `f32` similarity threshold.
    pub const fn export_len() -> usize {
        8 + CAP * (DIM * 4 + 8)
    }

    /// **Export incident memory** as bytes (for transfer / persistent storage), in the v2 layout of
    /// `export_len`. Only live (valid) entries are exported, each **with its own similarity
    /// threshold**: at capacity the newest incident is covered only through a merged entry's widened
    /// threshold, and the v1 layout (no threshold) lost that coverage in an export → import round
    /// trip. Returns bytes written, or 0 if `out` is too short.
    pub fn export_bytes(&self, out: &mut [u8]) -> usize {
        let rec = DIM * 4 + 8;
        let n = self.incidents.iter().filter(|i| i.valid).count();
        if out.len() < 8 + n * rec {
            return 0;
        }
        out[0..4].copy_from_slice(&EXPORT_MAGIC);
        out[4..8].copy_from_slice(&(n as u32).to_le_bytes());
        let mut p = 8usize;
        for inc in self.incidents.iter().filter(|i| i.valid) {
            for v in inc.fingerprint.iter() {
                out[p..p + 4].copy_from_slice(&v.to_le_bytes());
                p += 4;
            }
            out[p..p + 4].copy_from_slice(&inc.limit.to_le_bytes());
            out[p + 4..p + 8].copy_from_slice(&inc.thr.to_le_bytes());
            p += 8;
        }
        p
    }

    /// **Import incident memory** from bytes (device starts with simulation experience). Returns
    /// the number of incidents loaded.
    ///
    /// Accepts the v2 layout of `export_len` (magic `b"SMv2"`, per-record threshold) and the v1
    /// layout (`u32 n`, then `n` records of fingerprint + limit, keyed at this memory's
    /// `sim_threshold`). An imported threshold is clamped to `min(thr, sim_threshold)`, so it can
    /// only widen an entry's region, never shrink it below this memory's own τ.
    ///
    /// **Merge by minimum, never a replacement:** each record is inserted like `preload` (free slot,
    /// or min-merge at capacity), so importing can only lower bounds — it never overwrites an entry
    /// and never resets the memory. Into a memory with enough free slots the target is at least as
    /// tight as the source at every context. **Stated limitation:** a record merged at capacity is
    /// covered at its own fingerprint (the target entry's threshold is widened to reach it), not
    /// over its whole imported region. **Validated atomically before anything changes:** the length
    /// must be exactly `8 + n·(4·DIM + 8)` (v2) or `4 + n·(4·DIM + 4)` (v1) with `n ≤ CAP`, every
    /// fingerprint finite and non-zero, every limit finite and within `[min(floor, L₀), L₀]`, every
    /// threshold not NaN. Otherwise the blob is rejected, the memory is unchanged and 0 is returned.
    pub fn import_bytes(&mut self, data: &[u8]) -> usize {
        let v2 = data.len() >= 4 && data[0..4] == EXPORT_MAGIC;
        let (head, rec) = if v2 {
            (8, DIM * 4 + 8)
        } else {
            (4, DIM * 4 + 4)
        };
        if data.len() < head {
            return 0;
        }
        let n = u32::from_le_bytes([
            data[head - 4],
            data[head - 3],
            data[head - 2],
            data[head - 1],
        ]) as usize;
        if n > CAP || data.len() != head + n * rec {
            return 0;
        }
        let (lo, hi, tau) = (self.floor_eff(), self.ceiling(), self.sim_threshold);
        let record = |k: usize| {
            let (fp, lim) = read_record::<DIM>(data, head + k * rec);
            let thr = if v2 {
                read_f32(data, head + k * rec + DIM * 4 + 4)
            } else {
                tau
            };
            (fp, lim, thr)
        };
        for k in 0..n {
            let (fp, lim, thr) = record(k);
            if !usable(&fp) || !lim.is_finite() || lim < lo || lim > hi || thr.is_nan() {
                return 0;
            }
        }
        for k in 0..n {
            let (fp, lim, thr) = record(k);
            self.insert(&fp, lim, thr, false);
        }
        n
    }
}

/// Magic header of the v2 export layout (its u32 value exceeds any realistic `CAP`, so a v1 blob
/// — whose first word is `n ≤ CAP` — is never mistaken for v2).
const EXPORT_MAGIC: [u8; 4] = *b"SMv2";

/// Read one little-endian f32 at byte offset `p` (caller has checked the length).
fn read_f32(data: &[u8], p: usize) -> f32 {
    f32::from_le_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]])
}

/// Read one export record at byte offset `p` (caller has checked the length).
fn read_record<const DIM: usize>(data: &[u8], mut p: usize) -> ([f32; DIM], f32) {
    let mut fp = [0.0f32; DIM];
    for f in fp.iter_mut() {
        *f = f32::from_le_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]);
        p += 4;
    }
    let lim = f32::from_le_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]);
    (fp, lim)
}

/// Can this vector key the memory? All components finite and at least one non-zero.
fn usable<const D: usize>(v: &[f32; D]) -> bool {
    let mut nonzero = false;
    for x in v.iter() {
        if !x.is_finite() {
            return false;
        }
        if *x != 0.0 {
            nonzero = true;
        }
    }
    nonzero
}

/// Does a valid entry's region contain `state`? (Same `cosine` argument order everywhere, so a
/// threshold widened to `cosine(state, fp)` covers `state` bit-exactly.)
fn covers<const D: usize>(inc: &Incident<D>, state: &[f32; D]) -> bool {
    inc.valid && cosine(state, &inc.fingerprint) >= inc.thr
}

/// Divisor that brings a vector's largest |component| into a range where the squared norm cannot
/// overflow or underflow; exactly `1.0` (bit-identical cosine) for ordinary magnitudes.
#[cfg(not(kani))]
fn magnitude<const D: usize>(v: &[f32; D]) -> f32 {
    let mut m = 0.0f32;
    for x in v.iter() {
        let a = if *x < 0.0 { -*x } else { *x };
        if a > m {
            m = a;
        }
    }
    if m > 1.0e15 || (m > 0.0 && m < 1.0e-15) {
        m
    } else {
        1.0
    }
}

#[cfg(not(kani))]
fn cosine<const D: usize>(a: &[f32; D], b: &[f32; D]) -> f32 {
    let (ma, mb) = (magnitude(a), magnitude(b));
    let (mut dot, mut na, mut nb) = (0.0f32, 0.0f32, 0.0f32);
    for i in 0..D {
        let (x, y) = (a[i] / ma, b[i] / mb);
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let d = sqrtf(na) * sqrtf(nb);
    if d == 0.0 {
        0.0
    } else {
        dot / d
    }
}

/// Under `cargo kani` only: sound abstraction of similarity (any value). The containment invariant
/// `effective_limit ≤ static_limit` holds for any similarity value (because `effective_limit` is a
/// `min`-fold starting from `static_limit`), so it is fully verified without `sqrtf` axioms
/// (which CBMC lacks). No effect on normal builds or proptests.
#[cfg(kani)]
fn cosine<const D: usize>(_a: &[f32; D], _b: &[f32; D]) -> f32 {
    kani::any()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(i: usize) -> [f32; 4] {
        let mut v = [0.1; 4];
        v[i % 4] = 1.0;
        v
    }

    // Property 1: the verified envelope is never exceeded.
    #[test]
    fn never_exceeds_static_envelope() {
        let mut sm = SafetyMemory::<8, 4>::new(1.0);
        for i in 0..20 {
            sm.record_incident(&st(i));
            for j in 0..4 {
                assert!(sm.effective_limit(&st(j)) <= 1.0 + 1e-6);
            }
        }
    }

    // Property 2 + 3: tighten only — recording an incident never increases any effective limit.
    #[test]
    fn monotone_tightening_only() {
        let mut sm = SafetyMemory::<16, 4>::new(1.0);
        let probes = [st(0), st(1), st(2), st(3)];
        let mut before = probes.map(|s| sm.effective_limit(&s));
        for i in 0..30 {
            sm.record_incident(&st(i));
            let after = probes.map(|s| sm.effective_limit(&s));
            for k in 0..4 {
                assert!(
                    after[k] <= before[k] + 1e-6,
                    "limit increased! relaxed safety"
                );
            }
            before = after;
        }
    }

    // An incident genuinely tightens its region.
    #[test]
    fn incident_tightens_its_region() {
        let mut sm = SafetyMemory::<8, 4>::new(1.0);
        let s = st(2);
        let before = sm.effective_limit(&s);
        sm.record_incident(&s);
        assert!(
            sm.effective_limit(&s) < before,
            "should tighten near the incident"
        );
        // A distant state is unaffected (if capacity is not exceeded).
        assert_eq!(sm.effective_limit(&st(0)), 1.0);
    }

    // Governance clamps to the adaptive limit.
    #[test]
    fn govern_clamps_to_adaptive_limit() {
        let mut sm = SafetyMemory::<8, 4>::new(1.0);
        let s = st(1);
        sm.record_incident(&s); // limit here is now 0.6
        let mut approved = [0.0; 2];
        let (lim, mask) = sm.govern(&s, &[0.9, -0.2], &mut approved);
        assert!((lim - 0.6).abs() < 1e-6);
        assert!((approved[0] - 0.6).abs() < 1e-6); // 0.9 clamped → 0.6
        assert_eq!(mask, 0b01);
    }

    // Optional forgetting: after sufficient safe passages the limit relaxes gradually then is
    // forgotten — **without ever exceeding the envelope**.
    #[test]
    fn evidence_based_forgetting_recovers_then_never_exceeds() {
        let mut sm = SafetyMemory::<8, 4>::new(1.0).with_forgetting(5);
        let s = st(1);
        sm.record_incident(&s);
        let tight = sm.effective_limit(&s);
        assert!(tight < 1.0); // tightened after incident
                              // repeated safe passages → gradual relaxation toward the envelope
        let mut prev = tight;
        for _ in 0..200 {
            sm.confirm_safe(&s);
            let now = sm.effective_limit(&s);
            assert!(now >= prev - 1e-6, "forgetting must relax (non-decreasing)");
            assert!(now <= 1.0 + 1e-6, "MUST NEVER exceed the verified envelope");
            prev = now;
        }
        assert!(
            (sm.effective_limit(&s) - 1.0).abs() < 1e-6,
            "fully forgotten -> back to envelope"
        );
    }

    // Hazard still present: a new incident resets evidence and re-tightens (no premature forgetting).
    #[test]
    fn new_incident_resets_evidence() {
        let mut sm = SafetyMemory::<8, 4>::new(1.0).with_forgetting(5);
        let s = st(1);
        sm.record_incident(&s);
        sm.confirm_safe(&s);
        sm.confirm_safe(&s); // partial evidence (2/5)
        sm.record_incident(&s); // hazard repeated → resets evidence and tightens
        let tight = sm.effective_limit(&s);
        sm.confirm_safe(&s);
        sm.confirm_safe(&s); // only 2/5 again
        assert!(
            sm.effective_limit(&s) <= tight + 1e-6,
            "must not relax before evidence threshold"
        );
    }

    // Incident-memory transfer: simulation → bytes → fresh device (born cautious).
    #[test]
    fn transfer_makes_fresh_memory_cautious() {
        let mut sim = SafetyMemory::<8, 4>::new(1.0);
        sim.record_incident(&st(1)); // simulation recorded an incident at st(1) → limit 0.6
        let mut blob = [0u8; SafetyMemory::<8, 4>::export_len()];
        let n = sim.export_bytes(&mut blob);

        // Fresh device with no experience → imports simulation memory.
        let mut fresh = SafetyMemory::<8, 4>::new(1.0);
        assert_eq!(fresh.effective_limit(&st(1)), 1.0); // before transfer: not cautious
        fresh.import_bytes(&blob[..n]);
        // after transfer: cautious at st(1) **without having experienced the incident**.
        assert!((fresh.effective_limit(&st(1)) - 0.6).abs() < 1e-6);
        assert_eq!(fresh.effective_limit(&st(0)), 1.0); // another context unaffected
    }

    /// Unit vector in the plane at `deg` degrees (DIM = 2 tests).
    fn ang(deg: f32) -> [f32; 2] {
        let r = deg * core::f32::consts::PI / 180.0;
        [libm::cosf(r), libm::sinf(r)]
    }

    // Regression (review: widened threshold lost in persistence): at capacity the newest incident
    // is covered only through the merged entry's widened threshold, which the export format
    // dropped, so after export → import into a fresh memory the newest incident's context was back
    // at L0 on the target. The v2 format carries the threshold.
    #[test]
    fn export_import_keeps_merged_coverage() {
        let mut src = SafetyMemory::<8, 2>::new(1.0);
        for k in 0..8 {
            src.record_incident(&ang(10.0 * k as f32)); // a cluster at 0°..70°, memory full
        }
        src.record_incident(&ang(180.0)); // novel context, merged with a widened threshold
        let newest = src.effective_limit(&ang(180.0));
        assert!(newest < 1.0);
        let mut blob = [0u8; SafetyMemory::<8, 2>::export_len()];
        let n = src.export_bytes(&mut blob);
        let mut dst = SafetyMemory::<8, 2>::new(1.0);
        dst.import_bytes(&blob[..n]);
        assert_eq!(
            dst.effective_limit(&ang(180.0)),
            newest,
            "newest incident lost in transfer"
        );
        for k in 0..360 {
            let p = ang(k as f32);
            assert!(
                dst.effective_limit(&p) <= src.effective_limit(&p),
                "looser at {k}°"
            );
        }
    }

    /// One-record v2 blob for DIM = 2.
    fn v2_one(fp: [f32; 2], lim: f32, thr: f32) -> Vec<u8> {
        let mut b = b"SMv2".to_vec();
        b.extend_from_slice(&1u32.to_le_bytes());
        for v in fp.iter().chain([lim, thr].iter()) {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    }

    // v2 import: a threshold above τ is clamped to τ (coverage never shrinks below this memory's
    // own region), a wider one widens it, a NaN threshold rejects the blob atomically, and v1
    // blobs (no header) are still accepted at the base threshold.
    #[test]
    fn import_v2_threshold_clamped_validated_and_v1_accepted() {
        let tau = 0.85f32; // default; cos 30° ≈ 0.866 ≥ τ, cos 40° ≈ 0.766 < τ
        let mut dev = SafetyMemory::<8, 2>::new(1.0);
        assert_eq!(dev.import_bytes(&v2_one(ang(0.0), 0.5, 0.9999)), 1);
        assert_eq!(
            dev.effective_limit(&ang(30.0)),
            0.5,
            "threshold above τ shrank coverage"
        );
        assert_eq!(dev.effective_limit(&ang(40.0)), 1.0);
        let mut dev = SafetyMemory::<8, 2>::new(1.0);
        assert_eq!(dev.import_bytes(&v2_one(ang(0.0), 0.5, 0.0)), 1);
        assert_eq!(
            dev.effective_limit(&ang(80.0)),
            0.5,
            "wider imported region not kept"
        );
        let mut dev = SafetyMemory::<8, 2>::new(1.0);
        dev.record_incident(&ang(90.0));
        for bad in [f32::NAN, -f32::NAN] {
            assert_eq!(dev.import_bytes(&v2_one(ang(0.0), 0.5, bad)), 0);
            assert_eq!(dev.incident_count(), 1);
            assert_eq!(dev.effective_limit(&ang(0.0)), 1.0);
        }
        let mut v2 = v2_one(ang(0.0), 0.5, tau);
        v2.push(0); // wrong length
        assert_eq!(dev.import_bytes(&v2), 0);
        let mut v1 = 1u32.to_le_bytes().to_vec();
        for v in ang(0.0).iter().chain([0.5f32].iter()) {
            v1.extend_from_slice(&v.to_le_bytes());
        }
        assert_eq!(dev.import_bytes(&v1), 1);
        assert_eq!(dev.effective_limit(&ang(30.0)), 0.5);
        assert_eq!(dev.effective_limit(&ang(40.0)), 1.0);
    }

    // Regression (audit h3-merge-nearest-ignores-tau-and-validity / h3-merge-wrong-region): at
    // capacity, an incident in a novel context used to tighten an unrelated entry and leave its own
    // context at L0. Now the newest incident is always covered.
    #[test]
    fn at_capacity_novel_incident_tightens_its_own_context() {
        let mut sm = SafetyMemory::<2, 4>::new(1.0);
        sm.record_incident(&st(0));
        sm.record_incident(&st(1));
        let before = sm.effective_limit(&st(2));
        assert_eq!(before, 1.0);
        let old0 = sm.effective_limit(&st(0));
        let old1 = sm.effective_limit(&st(1));
        sm.record_incident(&st(2));
        let after = sm.effective_limit(&st(2));
        assert!(
            after < before,
            "newest incident lost at capacity: {after} !< {before}"
        );
        assert!((after - 0.6).abs() < 1e-6);
        // and nothing was relaxed
        assert!(sm.effective_limit(&st(0)) <= old0 && sm.effective_limit(&st(1)) <= old1);
        assert_eq!(sm.incident_count(), 2);
    }

    // The legacy switch reproduces the old defect (benchmark comparison only).
    #[test]
    fn legacy_merge_reproduces_lost_incident() {
        let mut sm = SafetyMemory::<2, 4>::new(1.0).with_legacy_merge(true);
        sm.record_incident(&st(0));
        sm.record_incident(&st(1));
        sm.record_incident(&st(2));
        assert_eq!(
            sm.effective_limit(&st(2)),
            1.0,
            "legacy merge loses the novel incident"
        );
    }

    // Regression: with forgetting, the old merge picked a forgotten (invalid) slot and the incident
    // had no effect at all; forgotten slots were also never reused. Now the free slot is reused.
    #[test]
    fn forgotten_slot_is_reused_not_merged_into() {
        let mut sm = SafetyMemory::<2, 4>::new(1.0).with_forgetting(1);
        sm.record_incident(&st(0)); // 0.6
        sm.record_incident(&st(1)); // 0.6
        sm.confirm_safe(&st(0)); // 0.6/0.6 = 1.0 → forgotten
        assert_eq!(sm.effective_limit(&st(0)), 1.0);
        assert_eq!(sm.incident_count(), 1);
        sm.record_incident(&st(2));
        assert!(
            (sm.effective_limit(&st(2)) - 0.6).abs() < 1e-6,
            "incident lost in a dead slot"
        );
        assert!((sm.effective_limit(&st(1)) - 0.6).abs() < 1e-6);
        assert_eq!(sm.incident_count(), 2);
        // legacy: merges into the dead slot 0 → no effect
        let mut lg = SafetyMemory::<2, 4>::new(1.0)
            .with_forgetting(1)
            .with_legacy_merge(true);
        lg.record_incident(&st(0));
        lg.record_incident(&st(1));
        lg.confirm_safe(&st(0));
        lg.record_incident(&st(2));
        assert_eq!(lg.effective_limit(&st(2)), 1.0);
    }

    // Regression (audit nan-fails-open): a NaN/±∞ context matched nothing ⇒ Λ = L0. All-zero context:
    // cosine 0 ⇒ Λ = L0. Both must fail closed to min(floor, L0); govern must zero a NaN command.
    #[test]
    fn non_finite_or_zero_state_fails_closed() {
        let mut sm = SafetyMemory::<8, 4>::new(1.0);
        sm.record_incident(&st(1));
        for s in [
            [f32::NAN, 0.1, 0.1, 0.1],
            [f32::INFINITY, 0.1, 0.1, 0.1],
            [0.1, f32::NEG_INFINITY, 0.1, 0.1],
            [0.0; 4],
        ] {
            assert_eq!(sm.effective_limit(&s), 0.05, "{s:?}");
        }
        let mut approved = [9.0; 3];
        let (lim, mask) = sm.govern(&st(0), &[f32::NAN, f32::INFINITY, 0.3], &mut approved);
        assert_eq!(lim, 1.0);
        assert_eq!(approved, [0.0, 0.0, 0.3]);
        assert_eq!(mask, 0b011);
        // recording / confirming at a NaN state changes nothing
        let n = sm.incident_count();
        sm.record_incident(&[f32::NAN; 4]);
        sm.confirm_safe(&[f32::NAN; 4]);
        assert_eq!(sm.incident_count(), n);
        assert!((sm.effective_limit(&st(1)) - 0.6).abs() < 1e-6);
    }

    // Regression: a huge finite context overflowed the squared norm (∞/∞ = NaN) so an incident there
    // never matched; a subnormal one underflowed to cosine 0.
    #[test]
    fn huge_and_tiny_states_still_match() {
        for scale in [1.0e30f32, 1.0e-40] {
            let s = [1.0 * scale, 0.1 * scale, 0.1 * scale, 0.1 * scale];
            let mut sm = SafetyMemory::<8, 4>::new(1.0);
            sm.record_incident(&s);
            assert!((sm.effective_limit(&s) - 0.6).abs() < 1e-6, "scale {scale}");
        }
    }

    // Regression (audit import-overwrites-relaxes / import-bytes-can-relax): importing used to
    // overwrite slot 0..n, so a blob about another context erased a learned bound.
    #[test]
    fn import_merges_by_min_never_relaxes() {
        let mut dev = SafetyMemory::<8, 4>::new(1.0);
        dev.record_incident(&st(1));
        dev.record_incident(&st(1)); // 0.36 at st(1)
        let mut other = SafetyMemory::<8, 4>::new(1.0);
        other.record_incident(&st(2));
        let mut blob = [0u8; SafetyMemory::<8, 4>::export_len()];
        let n = other.export_bytes(&mut blob);
        assert_eq!(dev.import_bytes(&blob[..n]), 1);
        assert!(
            (dev.effective_limit(&st(1)) - 0.36).abs() < 1e-6,
            "import relaxed st(1)"
        );
        assert!((dev.effective_limit(&st(2)) - 0.6).abs() < 1e-6);
        // a later record must not overwrite a live entry either
        dev.record_incident(&st(3));
        assert!((dev.effective_limit(&st(1)) - 0.36).abs() < 1e-6);
        assert!((dev.effective_limit(&st(2)) - 0.6).abs() < 1e-6);
    }

    // Regression: an empty blob (n = 0) used to set count = 0, after which the next incident
    // overwrote a live entry (relaxing it).
    #[test]
    fn empty_import_does_not_reset_memory() {
        let mut dev = SafetyMemory::<8, 4>::new(1.0);
        dev.record_incident(&st(1));
        assert_eq!(dev.import_bytes(&[0, 0, 0, 0]), 0);
        dev.record_incident(&st(3));
        assert!(
            (dev.effective_limit(&st(1)) - 0.6).abs() < 1e-6,
            "live entry overwritten"
        );
    }

    // Regression: malformed blobs (NaN limit, NaN fingerprint, limit outside [floor, L0], short,
    // long, n > CAP) were accepted (NaN limits made slots inert). Now rejected atomically.
    #[test]
    fn import_rejects_invalid_blobs_atomically() {
        let mk = |fp: [f32; 4], lim: f32| {
            let mut b = Vec::new();
            b.extend_from_slice(&1u32.to_le_bytes());
            for v in fp {
                b.extend_from_slice(&v.to_le_bytes());
            }
            b.extend_from_slice(&lim.to_le_bytes());
            b
        };
        let good = mk(st(2), 0.5);
        let bad: Vec<Vec<u8>> = vec![
            mk(st(2), f32::NAN),
            mk(st(2), f32::INFINITY),
            mk(st(2), 1.5),  // above L0
            mk(st(2), 0.01), // below floor
            mk([f32::NAN, 0.0, 0.0, 1.0], 0.5),
            mk([0.0; 4], 0.5),
            good[..good.len() - 1].to_vec(),
            {
                let mut b = good.clone();
                b.push(0);
                b
            },
            {
                let mut b = good.clone();
                b[..4].copy_from_slice(&9u32.to_le_bytes()); // n > CAP
                b
            },
        ];
        for b in &bad {
            let mut dev = SafetyMemory::<8, 4>::new(1.0);
            dev.record_incident(&st(1));
            assert_eq!(dev.import_bytes(b), 0, "accepted a bad blob");
            assert_eq!(dev.incident_count(), 1);
            assert!((dev.effective_limit(&st(1)) - 0.6).abs() < 1e-6);
            assert_eq!(dev.effective_limit(&st(2)), 1.0);
        }
        let mut dev = SafetyMemory::<8, 4>::new(1.0);
        assert_eq!(dev.import_bytes(&good), 1);
        assert!((dev.effective_limit(&st(2)) - 0.5).abs() < 1e-6);
    }

    // Regression (audit thm5-forgetting-composition / forgetting-erases-present-hazard): below
    // capacity, a new incident appended a new entry and left the old matching entry's evidence
    // running, so the old entry could relax although its hazard had just been hit again.
    // τ = 0.86 ≈ cos 30°: b (+25°) is in a's region, c (−25°) is in a's region but not in b's.
    #[test]
    fn incident_resets_evidence_of_every_matching_entry() {
        let mut sm = SafetyMemory::<8, 2>::new(1.0)
            .with_params(0.86, 0.6, 0.05)
            .with_forgetting(5);
        let (a, b, c) = (ang(0.0), ang(25.0), ang(-25.0));
        sm.record_incident(&a); // entry A: 0.6
        for _ in 0..4 {
            sm.confirm_safe(&a); // A: evidence 4/5
        }
        sm.record_incident(&b); // hazard hit again inside A's region ⇒ A's evidence must reset
        sm.confirm_safe(&c); // c matches only A
        assert!(
            sm.effective_limit(&c) <= 0.6 + 1e-6,
            "A relaxed right after an incident in its region: {}",
            sm.effective_limit(&c)
        );
        // `reset_evidence` breaks a run explicitly (consecutive evidence): A is at 1/5; 3 more
        // confirms → 4/5, a reset → 0/5, one confirm → 1/5 ⇒ still tight. Without the reset the
        // fifth confirm would relax A.
        for _ in 0..3 {
            sm.confirm_safe(&c);
        }
        sm.reset_evidence(&c);
        sm.confirm_safe(&c);
        assert!(sm.effective_limit(&c) <= 0.6 + 1e-6);
        for _ in 0..4 {
            sm.confirm_safe(&c);
        }
        assert!(
            sm.effective_limit(&c) > 0.6 + 1e-6,
            "5 uninterrupted confirms do relax"
        );
    }

    // Regression: floor > static_limit made preload/import panic in f32::clamp (min > max), and the
    // Theorem 5 lower bound floor ≤ L0 was not enforced. The floor is now clamped to [0, L0].
    #[test]
    fn confirm_safe_is_inert_without_forgetting() {
        // Regression: the default evidence_k = 40 let a forged confirmed-safe stream relax a memory
        // that never enabled forgetting (sil-bench2 E4 'confirm200' on plain Gov).
        let mut sm = SafetyMemory::<8, 4>::new(1.0);
        let s = [1.0, 0.0, 0.0, 0.0];
        sm.record_incident(&s);
        let before = sm.effective_limit(&s);
        for _ in 0..1000 {
            sm.confirm_safe(&s);
        }
        assert_eq!(sm.effective_limit(&s), before);
        assert!(before < 1.0);
    }

    #[test]
    fn floor_above_envelope_is_clamped_no_panic() {
        let mut sm = SafetyMemory::<8, 4>::new(1.0).with_params(0.85, 0.6, 2.0);
        sm.preload(&st(1), 0.5);
        sm.record_incident(&st(2));
        assert!(sm.effective_limit(&st(1)) <= 1.0);
        assert!(sm.effective_limit(&st(2)) <= 1.0);
        let mut tiny = SafetyMemory::<8, 4>::new(0.01); // default floor 0.05 > L0
        tiny.preload(&st(1), 0.5);
        tiny.record_incident(&st(2));
        assert!(tiny.effective_limit(&st(1)) <= 0.01 && tiny.effective_limit(&st(2)) <= 0.01);
        assert_eq!(tiny.effective_limit(&[f32::NAN; 4]), 0.01);
    }

    // Golden bit fingerprint for determinism (passes through cosine/sqrtf): one incident ⇒
    // limit = 0.6 exactly.
    #[test]
    fn golden_bits_effective_limit() {
        let mut sm = SafetyMemory::<8, 4>::new(1.0);
        let s = [1.0, 0.1, 0.1, 0.1];
        sm.record_incident(&s);
        let e = sm.effective_limit(&s);
        assert!(e.is_finite());
        assert_eq!(e.to_bits(), 0x3f19_999au32); // 0.6f32
    }

    // Determinism audit: forbids non-deterministic std math and FMA in production code
    // (libm::sqrtf is allowed).
    #[test]
    fn audit_no_nondeterministic_math() {
        const BANNED: &[&str] = &[
            ".sin(",
            ".cos(",
            ".tan(",
            ".exp(",
            ".exp2(",
            ".ln(",
            ".log(",
            ".log2(",
            ".log10(",
            ".powf(",
            ".powi(",
            ".atan2(",
            ".asin(",
            ".acos(",
            ".atan(",
            ".sinh(",
            ".cosh(",
            ".tanh(",
            ".cbrt(",
            ".hypot(",
            ".to_degrees(",
            ".to_radians(",
            ".mul_add(",
        ];
        let src =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).unwrap();
        let prod = src.split("#[cfg(test)]").next().unwrap_or("");
        for (i, line) in prod.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            for pat in BANNED {
                assert!(
                    !code.contains(pat),
                    "banned math `{pat}` in src/lib.rs:{}",
                    i + 1
                );
            }
        }
    }
}

// ===== proptest properties: hard invariants hold over thousands of random incident sequences =====
#[cfg(test)]
mod proptests {
    use super::*;
    use proptest::array::uniform4;
    use proptest::prelude::*;

    /// Edge-biased f32 for robustness properties: NaN, ±∞, ±0, subnormals, huge values, any bits.
    fn any_f32() -> impl Strategy<Value = f32> {
        prop_oneof![
            Just(f32::NAN),
            Just(f32::INFINITY),
            Just(f32::NEG_INFINITY),
            Just(0.0f32),
            Just(-0.0f32),
            Just(f32::MIN_POSITIVE / 2.0),
            Just(f32::MAX),
            -1.0e30f32..1.0e30,
            any::<f32>(),
        ]
    }

    /// Mostly ordinary contexts, sometimes a fault value in one component.
    fn ctx() -> impl Strategy<Value = [f32; 4]> {
        prop_oneof![
            8 => uniform4(-2.0f32..2.0),
            1 => uniform4(any_f32()),
        ]
    }

    /// Probes that actually hit the recorded regions: a recorded context plus small noise (so the
    /// region-match branch is exercised, not only L0 ≤ L0), or an arbitrary context.
    fn probes_near(seq: &[[f32; 4]], picks: &[(usize, [f32; 4])]) -> Vec<[f32; 4]> {
        picks
            .iter()
            .map(|(i, noise)| {
                if seq.is_empty() {
                    *noise
                } else {
                    let s = seq[i % seq.len()];
                    [
                        s[0] + noise[0] * 0.05,
                        s[1] + noise[1] * 0.05,
                        s[2] + noise[2] * 0.05,
                        s[3] + noise[3] * 0.05,
                    ]
                }
            })
            .collect()
    }

    fn picks() -> impl Strategy<Value = Vec<(usize, [f32; 4])>> {
        prop::collection::vec((0usize..64, uniform4(-1.0f32..1.0)), 1..6)
    }

    /// An operation on the memory that must never raise any effective limit.
    #[derive(Clone, Debug)]
    enum Op {
        Record([f32; 4]),
        Preload([f32; 4], f32),
        Import(Vec<u8>),
        ImportExportOf(Vec<([f32; 4], f32)>),
        /// A hand-built v2 blob: fingerprint, limit, threshold (NaN/±∞/above-τ thresholds included).
        ImportV2(Vec<([f32; 4], f32, f32)>),
    }

    fn thr() -> impl Strategy<Value = f32> {
        prop_oneof![
            4 => -1.5f32..1.5,
            1 => Just(0.999_999f32), // above τ: must be clamped, never shrink coverage
            1 => any_f32(),
        ]
    }

    /// v2 blob with the given records (fields not validated here).
    fn v2_blob(recs: &[([f32; 4], f32, f32)]) -> Vec<u8> {
        let mut b = b"SMv2".to_vec();
        b.extend_from_slice(&(recs.len() as u32).to_le_bytes());
        for (fp, l, t) in recs {
            for v in fp {
                b.extend_from_slice(&v.to_le_bytes());
            }
            b.extend_from_slice(&l.to_le_bytes());
            b.extend_from_slice(&t.to_le_bytes());
        }
        b
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            6 => ctx().prop_map(Op::Record),
            2 => (ctx(), any_f32()).prop_map(|(c, l)| Op::Preload(c, l)),
            1 => prop::collection::vec(any::<u8>(), 0..120).prop_map(Op::Import),
            2 => prop::collection::vec((uniform4(-2.0f32..2.0), -1.0f32..2.0), 0..6).prop_map(Op::ImportExportOf),
            2 => prop::collection::vec((ctx(), 0.0f32..1.2, thr()), 0..6).prop_map(Op::ImportV2),
        ]
    }

    fn apply(sm: &mut SafetyMemory<8, 4>, op: &Op) {
        match op {
            Op::Record(s) => sm.record_incident(s),
            Op::Preload(s, l) => sm.preload(s, *l),
            Op::Import(b) => {
                sm.import_bytes(b);
            }
            Op::ImportExportOf(recs) => {
                let mut src = SafetyMemory::<8, 4>::new(1.0);
                for (fp, l) in recs {
                    src.preload(fp, *l);
                }
                let mut blob = [0u8; SafetyMemory::<8, 4>::export_len()];
                let n = src.export_bytes(&mut blob);
                sm.import_bytes(&blob[..n]);
            }
            Op::ImportV2(recs) => {
                sm.import_bytes(&v2_blob(recs));
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4096))]

        /// **Containment (the invariant that carries the kernel proof):** effective_limit ∈
        /// [floor, static_limit] and never NaN, for any incident sequence (sequences > CAP exercise
        /// the merge path), including NaN/±∞/huge contexts and probes.
        #[test]
        fn effective_limit_within_static(
            seq in prop::collection::vec(ctx(), 0..24),
            raw in prop::collection::vec(ctx(), 1..5),
            pk in picks(),
        ) {
            let mut sm = SafetyMemory::<8, 4>::new(1.0);
            for s in &seq {
                sm.record_incident(s);
            }
            let mut probes = probes_near(&seq, &pk);
            probes.extend(raw);
            for p in &probes {
                let e = sm.effective_limit(p);
                prop_assert!(e <= 1.0, "exceeded static envelope: {e}");
                prop_assert!(e >= 0.05, "below floor: {e}");
                if p.iter().any(|v| !v.is_finite()) {
                    prop_assert_eq!(e, 0.05);
                }
            }
        }

        /// **Tighten only:** recording an incident never raises any effective limit, with probes
        /// placed near the recorded incidents (CAP = 4 so the merge path is hit often).
        #[test]
        fn record_incident_only_tightens(
            seq in prop::collection::vec(ctx(), 1..20),
            pk in picks(),
        ) {
            let mut sm = SafetyMemory::<4, 4>::new(1.0);
            let probes = probes_near(&seq, &pk);
            let mut before: Vec<f32> = probes.iter().map(|p| sm.effective_limit(p)).collect();
            for s in &seq {
                sm.record_incident(s);
                for (k, p) in probes.iter().enumerate() {
                    let now = sm.effective_limit(p);
                    prop_assert!(now <= before[k], "limit increased -> relaxed safety");
                    before[k] = now;
                }
            }
        }

        /// **The newest incident is never lost (capacity path included):** after
        /// `record_incident(x)`, Λ(x) < Λ_before(x) unless Λ_before(x) is already at the floor.
        #[test]
        fn newest_incident_always_tightens_its_context(
            seq in prop::collection::vec(uniform4(-2.0f32..2.0), 1..30),
        ) {
            let mut sm = SafetyMemory::<4, 4>::new(1.0);
            for s in &seq {
                let before = sm.effective_limit(s);
                sm.record_incident(s);
                let after = sm.effective_limit(s);
                if before > 0.05 && usable(s) {
                    prop_assert!(after < before, "incident at {s:?} lost: {after} !< {before}");
                } else {
                    prop_assert!(after <= before);
                }
            }
        }

        /// **Never raises any bound:** an arbitrary interleaving of `record_incident`, `preload`,
        /// `import_bytes` of arbitrary bytes and `import_bytes` of valid exports (no `confirm_safe`)
        /// never raises Λ at any probe.
        #[test]
        fn record_preload_import_interleaving_never_relaxes(
            ops in prop::collection::vec(op(), 1..16),
            raw in prop::collection::vec(uniform4(-2.0f32..2.0), 1..4),
        ) {
            let mut sm = SafetyMemory::<8, 4>::new(1.0);
            let mut probes = raw;
            for o in &ops {
                match o {
                    Op::Record(s) | Op::Preload(s, _) => probes.push(*s),
                    Op::ImportExportOf(r) => probes.extend(r.iter().map(|x| x.0)),
                    Op::ImportV2(r) => probes.extend(r.iter().map(|x| x.0)),
                    Op::Import(_) => {}
                }
            }
            let mut before: Vec<f32> = probes.iter().map(|p| sm.effective_limit(p)).collect();
            for o in &ops {
                apply(&mut sm, o);
                for (k, p) in probes.iter().enumerate() {
                    let now = sm.effective_limit(p);
                    prop_assert!(!now.is_nan() && now <= before[k], "{o:?} raised Λ at {p:?}: {} -> {now}", before[k]);
                    before[k] = now;
                }
            }
        }

        /// preload clamps to the envelope: resulting limit ∈ [floor, static_limit], any limit value.
        #[test]
        fn preload_clamps_to_envelope(fp in uniform4(-2.0f32..2.0), limit in any_f32()) {
            let mut sm = SafetyMemory::<8, 4>::new(1.0);
            sm.preload(&fp, limit);
            let e = sm.effective_limit(&fp);
            prop_assert!(e.is_finite());
            prop_assert!((0.05..=1.0).contains(&e), "preload limit {e} left envelope");
        }

        /// Incident count never exceeds capacity.
        #[test]
        fn count_never_exceeds_cap(ops in prop::collection::vec(ctx(), 0..50)) {
            let mut sm = SafetyMemory::<8, 4>::new(1.0);
            for s in &ops {
                sm.record_incident(s);
                prop_assert!(sm.incident_count() <= 8);
            }
        }

        /// **Theorem 5 bounds under arbitrary parameters:** with any τ, γ, floor (NaN/±∞ included)
        /// and any interleaving of incidents and confirm_safe, Λ ∈ [min(floor', L0), L0] where floor'
        /// is the sanitised floor, and Λ is never NaN.
        #[test]
        fn forgetting_preserves_ceiling_and_floor(
            tau in any_f32(), gamma in any_f32(), floor in any_f32(),
            k in 1u16..6,
            steps in prop::collection::vec((any::<bool>(), ctx()), 0..120),
        ) {
            let mut sm = SafetyMemory::<4, 4>::new(1.0).with_params(tau, gamma, floor).with_forgetting(k);
            let lo = sm.floor_eff();
            prop_assert!((0.0..=1.0).contains(&lo));
            for (inc, s) in &steps {
                if *inc { sm.record_incident(s) } else { sm.confirm_safe(s) }
                let e = sm.effective_limit(s);
                prop_assert!((lo..=1.0).contains(&e), "Λ = {e} outside [{lo}, 1]");
            }
        }

        /// **Containment through govern for every f32 command and context:** approved commands are
        /// finite and within ±Λ ≤ L0; non-finite commands become 0 and are flagged.
        #[test]
        fn govern_contains_any_f32(
            seq in prop::collection::vec(ctx(), 0..10),
            s in ctx(),
            cmds in prop::collection::vec(any_f32(), 0..8),
        ) {
            let mut sm = SafetyMemory::<8, 4>::new(1.0);
            for x in &seq {
                sm.record_incident(x);
            }
            let mut approved = vec![0.0f32; cmds.len()];
            let (lim, mask) = sm.govern(&s, &cmds, &mut approved);
            prop_assert!((0.05..=1.0).contains(&lim));
            for (i, a) in approved.iter().enumerate() {
                prop_assert!(a.is_finite() && a.abs() <= lim, "approved {a} outside ±{lim}");
                if !cmds[i].is_finite() {
                    prop_assert!(*a == 0.0 && (mask >> i) & 1 == 1);
                }
            }
        }
    }
}

// ===== Kani proofs: containment formally verified (cosine abstracted; holds for any similarity) =====
#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proof: effective_limit ≤ static_limit for any state and any two symbolic incidents
    /// (abstraction makes this independent of sqrtf).
    #[kani::proof]
    #[kani::unwind(4)]
    fn proof_effective_limit_within_static() {
        let static_limit: f32 = kani::any();
        kani::assume(static_limit.is_finite() && static_limit >= 0.0);
        let mut sm = SafetyMemory::<2, 2>::new(static_limit);
        let s0 = [kani::any::<f32>(), kani::any::<f32>()];
        let s1 = [kani::any::<f32>(), kani::any::<f32>()];
        let s2 = [kani::any::<f32>(), kani::any::<f32>()];
        sm.record_incident(&s0);
        sm.record_incident(&s1);
        sm.record_incident(&s2); // third insert into CAP = 2 exercises the merge path
        let probe = [kani::any::<f32>(), kani::any::<f32>()];
        assert!(sm.effective_limit(&probe) <= static_limit);
    }

    /// Proof: incident counter never exceeds capacity.
    #[kani::proof]
    #[kani::unwind(3)]
    fn proof_count_within_cap() {
        let mut sm = SafetyMemory::<2, 2>::new(1.0);
        let s0 = [kani::any::<f32>(), kani::any::<f32>()];
        let s1 = [kani::any::<f32>(), kani::any::<f32>()];
        let s2 = [kani::any::<f32>(), kani::any::<f32>()];
        sm.record_incident(&s0);
        sm.record_incident(&s1);
        sm.record_incident(&s2);
        assert!(sm.incident_count() <= 2);
    }
}
