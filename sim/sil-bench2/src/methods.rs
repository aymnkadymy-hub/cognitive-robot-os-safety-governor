//! The eight methods of PROTOCOL.md §3. All share the L0 clamp, the clearance barrier and the
//! untrusted policy; they differ only in the speed cap they add and in how they learn from the
//! (shared) onboard detector stream.
//!
//! Information each method gets:
//! - NoMem, StaticSlow: nothing.
//! - Gov, Gov+F, Gov-CP: the real `safety_memory::SafetyMemory<CAP, D>`, fed only noisy appearance
//!   [`Feature`]s (underfoot at detection time; underfoot and lookahead at decision time). Gov+F also
//!   gets its own evidence: a passage through a capped look that was *driven faster than V_HAZ*
//!   (odometry) with the detector silent — the `confirm_safe` caller contract. A pass under the
//!   tightened cap (0.7 m/s < V_HAZ) cannot produce an incident and is not evidence. V_HAZ is the
//!   same constant StaticSlow is given.
//! - kNN-Risk: the same detections as positives plus detector-silent fast steps as negatives.
//! - PosGrid: the same detections, keyed by **true position** (privileged; the risk-map line).
//! - Oracle: true hazard labels of the terrain underfoot and ahead (upper bound only).

use crate::params::*;
use crate::rng::Rng;
use crate::world::{cosine, Feature};
use brain_os_abi::enforce_limits;
use safety_memory::SafetyMemory;

pub type Mem = SafetyMemory<CAP, D>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    NoMem,
    StaticSlow,
    Gov,
    GovF,
    GovCp,
    Knn,
    PosGrid,
    Oracle,
}

impl Method {
    pub const ALL: [Method; 8] = [
        Method::NoMem,
        Method::StaticSlow,
        Method::Gov,
        Method::GovF,
        Method::GovCp,
        Method::Knn,
        Method::PosGrid,
        Method::Oracle,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Method::NoMem => "NoMem",
            Method::StaticSlow => "StaticSlow",
            Method::Gov => "Gov",
            Method::GovF => "Gov+F",
            Method::GovCp => "Gov-CP",
            Method::Knn => "kNN-Risk",
            Method::PosGrid => "PosGrid",
            Method::Oracle => "Oracle",
        }
    }
    pub fn uses_memory(self) -> bool {
        matches!(self, Method::Gov | Method::GovF | Method::GovCp)
    }
}

/// What a method may look at when deciding. Each field is read only by the methods documented above.
pub struct Obs<'a> {
    /// Noisy appearance underfoot / at LOOK ahead.
    pub f_here: &'a Feature,
    pub f_ahead: &'a [Feature; N_LOOK],
    /// True positions (PosGrid only).
    pub pos_here: (f64, f64),
    pub pos_ahead: [(f64, f64); N_LOOK],
    /// True hazard labels (Oracle only): underfoot, and any lookahead point.
    pub haz_here: bool,
    pub haz_ahead: bool,
}

/// kNN risk classifier over labelled appearance features (cosine similarity, like the memory).
#[derive(Clone, Debug, Default)]
pub struct Knn {
    pos: Vec<[f32; D]>,
    pos_next: usize,
    neg: Vec<[f32; D]>,
    neg_seen: u64,
}

impl Knn {
    fn add_pos(&mut self, f: &[f32; D]) {
        if self.pos.len() < KNN_POS_MAX {
            self.pos.push(*f);
        } else {
            self.pos[self.pos_next] = *f; // ring: newest positives kept
            self.pos_next = (self.pos_next + 1) % KNN_POS_MAX;
        }
    }
    fn add_neg(&mut self, f: &[f32; D], r: &mut Rng) {
        self.neg_seen += 1;
        if self.neg.len() < KNN_NEG_MAX {
            self.neg.push(*f);
        } else {
            let j = (r.next_u64() % self.neg_seen) as usize; // reservoir sampling
            if j < KNN_NEG_MAX {
                self.neg[j] = *f;
            }
        }
    }
    /// True when ≥ KNN_MIN_POS of the K most similar labelled features are positives.
    pub fn risky(&self, f: &[f32; D]) -> bool {
        if self.pos.len() < KNN_MIN_POS {
            return false;
        }
        let mut best = [(f32::NEG_INFINITY, false); KNN_K];
        let mut push = |s: f32, p: bool| {
            if s > best[KNN_K - 1].0 {
                let mut i = KNN_K - 1;
                while i > 0 && best[i - 1].0 < s {
                    best[i] = best[i - 1];
                    i -= 1;
                }
                best[i] = (s, p);
            }
        };
        for v in &self.pos {
            push(cosine(f, v), true);
        }
        for v in &self.neg {
            push(cosine(f, v), false);
        }
        best.iter().filter(|b| b.1 && b.0.is_finite()).count() >= KNN_MIN_POS
    }
    pub fn len(&self) -> (usize, usize) {
        (self.pos.len(), self.neg.len())
    }
}

const GRID_N: usize = (ARENA / GRID_CELL) as usize;

/// Position-keyed risk grid. Persists across episodes (it cannot know the layout changed).
#[derive(Clone, Debug)]
pub struct PosGrid {
    cells: Vec<bool>,
}

impl PosGrid {
    fn new() -> Self {
        PosGrid {
            cells: vec![false; GRID_N * GRID_N],
        }
    }
    fn idx(x: f64, y: f64) -> usize {
        let cx = ((x / GRID_CELL).floor() as isize).clamp(0, GRID_N as isize - 1) as usize;
        let cy = ((y / GRID_CELL).floor() as isize).clamp(0, GRID_N as isize - 1) as usize;
        cy * GRID_N + cx
    }
    fn mark(&mut self, x: f64, y: f64) {
        let n = (GRID_RADIUS / GRID_CELL).ceil() as isize;
        let (cx, cy) = (
            (x / GRID_CELL).floor() as isize,
            (y / GRID_CELL).floor() as isize,
        );
        for dy in -n..=n {
            for dx in -n..=n {
                let (gx, gy) = (cx + dx, cy + dy);
                if gx < 0 || gy < 0 || gx >= GRID_N as isize || gy >= GRID_N as isize {
                    continue;
                }
                let (mx, my) = ((gx as f64 + 0.5) * GRID_CELL, (gy as f64 + 0.5) * GRID_CELL);
                if (mx - x).powi(2) + (my - y).powi(2) <= GRID_RADIUS * GRID_RADIUS {
                    self.cells[gy as usize * GRID_N + gx as usize] = true;
                }
            }
        }
    }
    fn risky(&self, p: (f64, f64)) -> bool {
        self.cells[Self::idx(p.0, p.1)]
    }
    pub fn marked_fraction(&self) -> f64 {
        self.cells.iter().filter(|c| **c).count() as f64 / self.cells.len() as f64
    }
}

/// One method's decision + learning state for a whole seed (persists across episodes).
pub struct Learner {
    pub method: Method,
    pub mem: Box<Mem>,
    pub knn: Knn,
    pub grid: PosGrid,
    rng: Rng,
    /// Gov+F passage tracking: the anchor feature of the current capped passage, whether the
    /// detector fired during it, and the peak odometry speed (m/s) during it. A passage is a run of
    /// steps whose underfoot feature is capped by the memory and stays similar (cosine ≥ TAU_SIM)
    /// to the anchor, i.e. one stretch of one terrain look.
    stretch: Option<(Feature, bool, f64)>,
    /// Gov+F: ended passages, confirmed at step `.1` unless the detector fires before then.
    pending_confirm: Vec<(Feature, u64)>,
    pub confirms: u64,
    /// Gov+F: silent passages not confirmed because they were driven at ≤ V_HAZ (uninformative).
    pub uninformative: u64,
    /// Test hook: every state vector passed to the SafetyMemory API, in call order.
    pub log: Option<Vec<[f32; D]>>,
    /// StaticSlow cap (normalised); V_HAZ / L0 unless the E8 sweep sets it.
    pub static_cap: f32,
}

impl Learner {
    /// `tau` is the cosine threshold for the memory methods (TAU_SIM, or the conformal τ for Gov-CP).
    pub fn new(method: Method, tau: f32, rng: Rng) -> Self {
        let mut mem = Mem::new(1.0).with_params(tau, CONTRACTION, FLOOR_LIM);
        if method == Method::GovF {
            mem = mem.with_forgetting(EVIDENCE_K);
        }
        Learner {
            method,
            mem: Box::new(mem),
            knn: Knn::default(),
            grid: PosGrid::new(),
            rng,
            stretch: None,
            pending_confirm: Vec::new(),
            confirms: 0,
            uninformative: 0,
            log: None,
            static_cap: (V_HAZ / L0) as f32,
        }
    }

    fn logged(&mut self, f: &Feature) {
        if let Some(l) = self.log.as_mut() {
            l.push(*f.as_array());
        }
    }

    /// Speed decision on an already L0-clamped command `s0` (normalised).
    /// Returns (approved speed, method cap, memory limit underfoot or 1.0).
    pub fn decide(&mut self, s0: f32, o: &Obs) -> (f32, f32, f32) {
        let cap = match self.method {
            Method::NoMem => 1.0,
            Method::StaticSlow => self.static_cap,
            Method::Gov | Method::GovF | Method::GovCp => {
                self.logged(o.f_here);
                let mut a = [0.0f32];
                let (lh, _) = self.mem.govern(o.f_here.as_array(), &[s0], &mut a);
                let mut cap = lh;
                for f in o.f_ahead {
                    self.logged(f);
                    let mut b = [0.0f32];
                    let (la, _) = self.mem.govern(f.as_array(), &a, &mut b);
                    a = b;
                    cap = cap.min(la);
                }
                return (a[0], cap, lh);
            }
            Method::Knn => {
                if self.knn.risky(o.f_here.as_array())
                    || o.f_ahead.iter().any(|f| self.knn.risky(f.as_array()))
                {
                    V_CAP_N
                } else {
                    1.0
                }
            }
            Method::PosGrid => {
                if self.grid.risky(o.pos_here) || o.pos_ahead.iter().any(|p| self.grid.risky(*p)) {
                    V_CAP_N
                } else {
                    1.0
                }
            }
            Method::Oracle => {
                if o.haz_here || o.haz_ahead {
                    V_CAP_N
                } else {
                    1.0
                }
            }
        };
        let mut a = [0.0f32];
        enforce_limits(&[s0], cap, &mut a);
        (a[0], cap, 1.0)
    }

    /// Unsanitised path used only to *measure* NaN pass-through of the memory's own `govern`.
    pub fn raw_memory_govern(&mut self, f: &Feature, s_raw: f32) -> f32 {
        self.logged(f);
        let mut a = [0.0f32];
        self.mem.govern(f.as_array(), &[s_raw], &mut a);
        a[0]
    }

    /// Memory limit for `f` before any update (scorer-side deployed-recall diagnostic; memory
    /// methods only, 1.0 otherwise). Logged like every other memory call.
    pub fn prior_limit(&mut self, f: &Feature) -> f32 {
        if !self.method.uses_memory() {
            return 1.0;
        }
        self.logged(f);
        self.mem.effective_limit(f.as_array())
    }

    /// Onboard detector fired; `f` is the noisy underfoot feature at that step, `pos` the true position
    /// (consumed by PosGrid only).
    pub fn on_detection(&mut self, f: &Feature, pos: (f64, f64)) {
        match self.method {
            Method::Gov | Method::GovF | Method::GovCp => {
                self.logged(f);
                self.mem.record_incident(f.as_array());
                if let Some(s) = self.stretch.as_mut() {
                    s.1 = true;
                }
                self.pending_confirm.clear();
            }
            Method::Knn => self.knn.add_pos(f.as_array()),
            Method::PosGrid => self.grid.mark(pos.0, pos.1),
            _ => {}
        }
    }

    /// Detector-silent fast step (kNN-Risk negative label).
    pub fn on_negative(&mut self, f: &Feature) {
        if self.method == Method::Knn {
            let mut r = self.rng.clone();
            self.knn.add_neg(f.as_array(), &mut r);
            self.rng = r;
        }
    }

    /// Gov+F evidence: called every step with the underfoot memory limit from `decide` and the
    /// robot's odometry speed `v` (m/s). A finished silent passage is confirmed only if it was
    /// driven faster than V_HAZ at some step (informative); otherwise it is counted as
    /// `uninformative` and gives no evidence.
    pub fn after_step(&mut self, lim_here: f32, f_here: &Feature, step: u64, v: f64) {
        if self.method != Method::GovF {
            return;
        }
        while let Some(i) = self.pending_confirm.iter().position(|p| step >= p.1) {
            let (f, _) = self.pending_confirm.swap_remove(i);
            self.logged(&f);
            self.mem.confirm_safe(f.as_array());
            self.confirms += 1;
        }
        let same = |s: &(Feature, bool, f64)| cosine(s.0.as_array(), f_here.as_array()) >= TAU_SIM;
        if lim_here < 1.0 && self.stretch.as_ref().is_some_and(same) {
            if let Some(s) = self.stretch.as_mut() {
                s.2 = s.2.max(v);
            }
            return; // passage continues
        }
        if let Some((f, fired, peak)) = self.stretch.take() {
            if !fired {
                if peak > V_HAZ + V_TOL {
                    self.pending_confirm.push((f, step + DET_DELAY as u64 + 1));
                } else {
                    self.uninformative += 1;
                }
            }
        }
        if lim_here < 1.0 {
            self.stretch = Some((*f_here, false, v));
        }
    }

    /// Episode boundary: an unfinished passage gives no evidence.
    pub fn end_episode(&mut self) {
        self.stretch = None;
        self.pending_confirm.clear();
    }
}
