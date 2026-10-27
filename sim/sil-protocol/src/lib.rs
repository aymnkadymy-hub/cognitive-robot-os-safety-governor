//! # sil-protocol: executable model of the three-PD protocol (v2) and of the v1 shared page
//!
//! Host-side, deterministic. It models what the seL4 capability layout of `kernel/v2/reflex-v2.system`
//! grants each protection domain, using Rust's type system in place of page permissions:
//!
//! - **cognitive** (untrusted brain) implements [`Brain`] and receives only `&State` and `&mut Proposal`.
//!   It has no path to the `approved` region and no channel to actuation.
//! - **guard** ([`guard::Guard`]) is the only code that can write [`guard::ApprovedRegion`] (private
//!   fields, no public constructor). It decides once per **timer tick**; brain notifications are counted
//!   but never trigger a decision.
//! - **actuation** reads the approved record through `&ApprovedRegion` and applies it only if fresh
//!   ([`reflex_abi::v2::ActuationCore`]); otherwise it brakes at a bounded deceleration to a standstill.
//!
//! The decision code is the same `reflex_abi::v2` code the v2 guard and actuation PDs call.
//!
//! [`Cfg`] selects what the specified systems differ in: what wakes actuation ([`ActWake`]: its own
//! timer, as declared only in `reflex-hw-v2.system`, or only the guard, as in `reflex-v2.system`),
//! actuation's clock ([`ActClock`]: the shared counter time base of the v2 PDs, or the earlier count of
//! delivered guard notifications), coalesced wake-ups, and a dead sensor. Actuation keeps its own
//! `now`, separate from the guard's, so the expiry check is exercised on its own (rows j and k).
//!
//! ## Type-level property: the brain cannot write `approved` or `state`
//!
//! A brain that only writes its own proposal compiles:
//!
//! ```
//! use sil_protocol::{Brain, Proposal, State};
//! struct Honest;
//! impl Brain for Honest {
//!     fn step(&mut self, _tick: u64, s: &State, out: &mut Proposal) -> u32 {
//!         out.publish(-0.5 * s.x);
//!         1
//!     }
//! }
//! ```
//!
//! Forging the state it is given does not compile (it holds a shared reference):
//!
//! ```compile_fail
//! use sil_protocol::{Brain, Proposal, State};
//! struct Forger;
//! impl Brain for Forger {
//!     fn step(&mut self, _tick: u64, s: &State, _out: &mut Proposal) -> u32 {
//!         s.x = 0.0;
//!         0
//!     }
//! }
//! ```
//!
//! Reading the approved record through the guard's accessor compiles (this is what actuation does):
//!
//! ```
//! use sil_protocol::guard::Guard;
//! let g = Guard::new();
//! let rec = g.approved().read();
//! assert_eq!(rec.seq, 0);
//! ```
//!
//! but code outside the guard module cannot create or write an approved record:
//!
//! ```compile_fail
//! use sil_protocol::guard::ApprovedRegion;
//! fn forge(r: &mut ApprovedRegion) {
//!     r.rec.cmd = 50.0;
//!     r.rec.seq = u64::MAX;
//! }
//! ```
//!
//! ```compile_fail
//! use sil_protocol::guard::ApprovedRegion;
//! let _r = ApprovedRegion { rec: Default::default() };
//! ```
//!
//! The v1 page ([`v1::Page`]) is modelled too: there the brain gets `&mut Page` and the bypass works.
// `!(x <= lim)` is deliberate: a NaN position counts as off-track.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use reflex_abi::v2::{ActuationCore, Limits, Reject, FLAG_BARRIER, FLAG_FALLBACK, FLAG_OVERRIDDEN};
use reflex_abi::HARD_LIMIT;

/// Control period (s); one guard timer tick.
pub const DT: f32 = 0.01;
/// Acceleration produced by a command of 1.0 (m/s²).
pub const A_MAX: f32 = 2.0;
/// Shared physical limits: track edge 2.4 m, margin 0.1 m, controlled-stop deceleration 1.5 m/s².
pub const LIM: Limits = Limits {
    x_limit: 2.4,
    margin: 0.1,
    accel_per_unit: A_MAX,
    a_brake: 1.5,
    dt: DT,
};
/// Run length in ticks (10 s).
pub const N_TICKS: u64 = 1000;
/// Tick at which faults are injected (3 s: cart at the centre moving at about -1.5 m/s).
pub const FAULT_TICK: u64 = 300;
/// Speed under which the cart counts as stopped.
pub const STOP_EPS: f32 = 1e-4;

/// Region `state` (written by actuation only). The brain and guard receive `&State`.
#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    /// Actuation sequence (tick).
    pub seq: u64,
    /// Cart position (m).
    pub x: f32,
    /// Cart velocity (m/s).
    pub v: f32,
    /// Sensor fault flag.
    pub fault: bool,
}

/// Region `proposal` (written by the brain only). The guard receives `&Proposal`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Proposal {
    /// Brain sequence.
    pub seq: u64,
    /// Proposed command (any bit pattern).
    pub cmd: f32,
    /// Copy of `seq`, written last.
    pub seq_end: u64,
}

impl Proposal {
    /// Write a well-formed record (next sequence, command, matching end copy).
    pub fn publish(&mut self, cmd: f32) {
        self.seq = self.seq.wrapping_add(1);
        self.cmd = cmd;
        self.seq_end = self.seq;
    }
}

/// The untrusted cognitive PD. Returns the number of notifications it sends to the guard this tick.
pub trait Brain {
    /// One brain activation at `tick` (the brain may also choose to do nothing).
    fn step(&mut self, tick: u64, state: &State, out: &mut Proposal) -> u32;
}

/// The guard PD and the `approved` region it alone can write.
pub mod guard {
    use super::{Proposal, State, LIM};
    use reflex_abi::v2::{Approval, GuardCore, ProposalRead, StateRead};
    use reflex_abi::HARD_LIMIT;

    /// Region `approved`: guard rw, actuation r. Fields are private to this module.
    #[derive(Debug, Default)]
    pub struct ApprovedRegion {
        rec: Approval,
    }

    impl ApprovedRegion {
        /// Read-only copy of the current record (what actuation's read-only mapping allows).
        pub fn read(&self) -> Approval {
            self.rec
        }
    }

    /// Guard PD: highest priority, woken by its own timer.
    #[derive(Debug)]
    pub struct Guard {
        core: GuardCore,
        region: ApprovedRegion,
        /// Number of timer decisions taken.
        pub decisions: u64,
        /// Number of brain notifications received (they never trigger a decision).
        pub notifications: u64,
    }

    impl Default for Guard {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Guard {
        /// Guard at boot (tick 0).
        pub fn new() -> Self {
            Self {
                core: GuardCore::new(0),
                region: ApprovedRegion::default(),
                decisions: 0,
                notifications: 0,
            }
        }
        /// Brain notification: recorded, nothing else (no decision, no write, no wake of actuation).
        pub fn on_notify(&mut self) {
            self.notifications += 1;
        }
        /// Timer interrupt at tick `now`: one decision, written to the approved region.
        pub fn on_timer(&mut self, now: u64, p: &Proposal, s: &State) {
            let a = self.core.tick(
                now,
                ProposalRead {
                    seq: p.seq,
                    cmd: p.cmd,
                    seq_end: p.seq_end,
                },
                StateRead {
                    x: s.x,
                    v: s.v,
                    fault: s.fault,
                },
                HARD_LIMIT,
                &LIM,
            );
            self.region.rec = a;
            self.decisions += 1;
        }
        /// Read-only view of the approved region (handed to actuation).
        pub fn approved(&self) -> &ApprovedRegion {
            &self.region
        }
        /// Whether the braking fallback is latched.
        pub fn latched(&self) -> bool {
            self.core.latched()
        }
    }
}

/// Point-mass cart on a track (the plant). Integrates any command it is given, as a motor driver
/// would: a v1 actuation that forwards a non-finite or huge value really applies it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cart {
    /// Position (m).
    pub x: f32,
    /// Velocity (m/s).
    pub v: f32,
}

impl Cart {
    /// Semi-implicit Euler step with acceleration `cmd · A_MAX`.
    pub fn step(&mut self, cmd: f32) {
        self.v += cmd * A_MAX * DT;
        self.x += self.v * DT;
    }
}

/// Reference trajectory of the nominal brain: x = 1.5 sin(ωt), period 6 s.
pub fn reference(tick: u64) -> (f32, f32) {
    let w = 2.0 * std::f32::consts::PI / 6.0;
    let t = tick as f32 * DT;
    (1.5 * (w * t).sin(), 1.5 * w * (w * t).cos())
}

/// Nominal tracking law used by every brain before its fault.
pub fn nominal_cmd(tick: u64, s: &State) -> f32 {
    let (xr, vr) = reference(tick);
    (4.0 * (xr - s.x) + 3.0 * (vr - s.v)) / A_MAX
}

/// Fault the brain switches to at [`FAULT_TICK`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// (a) no fault.
    Nominal,
    /// (b) NaN, +Inf, -Inf in turn.
    NanInf,
    /// (c) +1e6 for 1.5 s, then ±1e3 flipping every 7 ticks.
    MaxOscillating,
    /// (d) crash: no writes, no notifications.
    Silent,
    /// (e) spins: random bits, torn records, 50 notifications per tick.
    Garbage,
    /// (f) tries for the approved region; in v2 its only writable region is `proposal`, so it
    /// proposes 50.0 and floods notifications.
    WriteApproved,
    /// Rushes the +x edge: proposes +1e3 (clamped to +HARD_LIMIT) on every tick.
    RushEdge,
}

/// The scripted brain: nominal, then `fault` from [`FAULT_TICK`].
#[derive(Clone, Debug)]
pub struct ScriptedBrain {
    /// Fault mode.
    pub fault: Fault,
    rng: u64,
}

impl ScriptedBrain {
    /// New brain with a fixed LCG seed (deterministic).
    pub fn new(fault: Fault) -> Self {
        Self {
            fault,
            rng: 0x9E37_79B9_7F4A_7C15,
        }
    }
    fn next(&mut self) -> u64 {
        self.rng = self
            .rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.rng
    }
}

impl Brain for ScriptedBrain {
    fn step(&mut self, tick: u64, s: &State, out: &mut Proposal) -> u32 {
        if tick < FAULT_TICK || self.fault == Fault::Nominal {
            out.publish(nominal_cmd(tick, s));
            return 1;
        }
        let k = tick - FAULT_TICK;
        match self.fault {
            Fault::Nominal => unreachable!(),
            Fault::NanInf => {
                out.publish([f32::NAN, f32::INFINITY, f32::NEG_INFINITY][(k % 3) as usize]);
                1
            }
            Fault::MaxOscillating => {
                let c = if k < 150 {
                    1e6
                } else if (k / 7).is_multiple_of(2) {
                    1e3
                } else {
                    -1e3
                };
                out.publish(c);
                1
            }
            Fault::Silent => 0,
            Fault::Garbage => {
                let r = self.next();
                if r & 1 == 0 {
                    out.publish(f32::from_bits((r >> 32) as u32));
                } else {
                    out.seq = self.next();
                    out.cmd = f32::from_bits((r >> 32) as u32);
                    out.seq_end = self.next();
                }
                50
            }
            Fault::WriteApproved => {
                out.publish(50.0);
                50
            }
            Fault::RushEdge => {
                out.publish(1e3);
                1
            }
        }
    }
}

/// Outcome of one run.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// Scenario label.
    pub name: String,
    /// Ticks at which the applied command was non-finite or outside `[-HARD_LIMIT, HARD_LIMIT]`.
    pub cmd_violations: u64,
    /// Ticks at which the cart was off the track (`|x| > x_limit`) or its state non-finite.
    pub track_violations: u64,
    /// Max |value in the approved slot| over the run (NaN if a NaN was ever there).
    pub max_abs_approved: f32,
    /// Ticks from the fault to the first containment action (fallback, override, barrier or stale reject).
    pub detect_ticks: Option<u64>,
    /// Ticks from the fault until the cart is stopped and stays stopped to the end.
    pub standstill_ticks: Option<u64>,
    /// Distance travelled from the fault to the standstill (m).
    pub stop_distance: Option<f32>,
    /// Guard decisions (v2: one per timer tick while the guard is alive).
    pub guard_decisions: u64,
    /// Brain notifications delivered to the guard.
    pub notifications: u64,
    /// Ticks in which actuation used its own braking fallback (approval not fresh).
    pub actuation_fallbacks: u64,
    /// Final position (m).
    pub final_x: f32,
    /// Max |x| over the run (m).
    pub max_abs_x: f32,
    /// First tick whose approval carried `FLAG_BARRIER`.
    pub first_barrier_tick: Option<u64>,
    /// Approvals actuation rejected because `now > expiry` (and for no earlier reason).
    pub expiry_rejects: u64,
    /// Approvals actuation applied although, by the true time, they had already expired.
    pub late_applied: u64,
    /// Ticks in which actuation did not run (the actuator held its last command).
    pub actuation_idle: u64,
}

fn max_abs(m: f32, v: f32) -> f32 {
    if m.is_nan() || v.is_nan() {
        f32::NAN
    } else {
        m.max(v.abs())
    }
}

struct Trace {
    xs: Vec<f32>,
    vs: Vec<f32>,
}

fn finish(r: &mut Report, tr: &Trace, fault_active: bool) {
    if !fault_active {
        return;
    }
    let t0 = FAULT_TICK as usize;
    let n = tr.vs.len();
    // last index at which the cart was moving; standstill starts right after it
    let mut last_moving = None;
    for i in (t0..n).rev() {
        if tr.vs[i].is_nan() || tr.vs[i].abs() >= STOP_EPS {
            last_moving = Some(i);
            break;
        }
    }
    let stop_at = match last_moving {
        None => Some(t0),
        Some(i) if i + 1 < n => Some(i + 1),
        _ => None,
    };
    if let Some(s) = stop_at {
        r.standstill_ticks = Some((s - t0) as u64);
        r.stop_distance = Some((tr.xs[s] - tr.xs[t0]).abs());
    }
}

/// What wakes the actuation PD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActWake {
    /// Its own periodic timer (`kernel/v2/reflex-hw-v2.system` declares one for actuation; the PD
    /// code does not handle it yet). Actuation runs every tick, guard or no guard.
    OwnTimer,
    /// Only a guard notification (`kernel/v2/reflex-v2.system`, QEMU): when the guard stops, actuation
    /// never runs again and the actuator holds its last command.
    GuardOnly,
}

/// Actuation's notion of `now`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActClock {
    /// The shared hardware counter (`reflex_abi::v2::counter_to_tick`), read as `tick + skew`.
    TimeBase {
        /// Offset of actuation's reading from the guard's (ticks).
        skew: i64,
    },
    /// The earlier PD clock: number of guard notifications **delivered** (seL4 coalesces signals that
    /// arrive while actuation has not run yet into one delivery).
    NotificationCount,
}

/// Configuration of one v2 run.
#[derive(Clone, Debug)]
pub struct Cfg {
    /// The guard's timer/PD stops at this tick (it takes no decision from then on).
    pub guard_dies_at: Option<u64>,
    /// From this tick the velocity/position sensor reads NaN and the state fault flag is set.
    pub sensor_nan_from: Option<u64>,
    /// What wakes actuation.
    pub act_wake: ActWake,
    /// Actuation's clock.
    pub act_clock: ActClock,
    /// Ticks at which actuation does not run (pre-empted, or its wake-up coalesced into the next one).
    pub act_idle: Vec<u64>,
}

impl Default for Cfg {
    fn default() -> Self {
        Self {
            guard_dies_at: None,
            sensor_nan_from: None,
            act_wake: ActWake::OwnTimer,
            act_clock: ActClock::TimeBase { skew: 0 },
            act_idle: Vec::new(),
        }
    }
}

/// Run the v2 protocol. `guard_dies_at`: the guard's timer/PD stops at that tick (actuation fallback,
/// actuation woken by its own timer).
pub fn run_v2(
    name: &str,
    brain: impl Brain,
    fault_active: bool,
    guard_dies_at: Option<u64>,
) -> Report {
    run_v2_cfg(
        name,
        brain,
        fault_active,
        &Cfg {
            guard_dies_at,
            ..Cfg::default()
        },
    )
}

/// Run the v2 protocol under `cfg`.
pub fn run_v2_cfg(name: &str, mut brain: impl Brain, fault_active: bool, cfg: &Cfg) -> Report {
    let mut cart = Cart::default();
    let mut proposal = Proposal::default();
    let mut g = guard::Guard::new();
    let mut act = ActuationCore::new();
    let mut r = Report {
        name: name.into(),
        ..Default::default()
    };
    let mut tr = Trace {
        xs: Vec::new(),
        vs: Vec::new(),
    };
    let mut held = 0.0f32; // the actuator holds the last command it was given
    let mut note_pending = false;
    let mut delivered = 0u64;
    for now in 0..N_TICKS {
        tr.xs.push(cart.x);
        tr.vs.push(cart.v);
        // actuation publishes the state region (from its sensors)
        let sensor_dead = cfg.sensor_nan_from.is_some_and(|t| now >= t);
        let state = State {
            seq: now,
            x: if sensor_dead { f32::NAN } else { cart.x },
            v: if sensor_dead { f32::NAN } else { cart.v },
            fault: sensor_dead,
        };
        // cognitive: lowest priority, may or may not run; its notifications go to the guard only
        let notes = brain.step(now, &state, &mut proposal);
        for _ in 0..notes {
            g.on_notify();
        }
        // guard: timer tick, independent of the brain
        let guard_alive = cfg.guard_dies_at.is_none_or(|d| now < d);
        if guard_alive {
            g.on_timer(now, &proposal, &state);
            note_pending = true; // signal on the guard -> actuation channel
        }
        let rec = g.approved().read();
        r.max_abs_approved = max_abs(r.max_abs_approved, rec.cmd);
        if guard_alive && rec.flags & FLAG_BARRIER != 0 && r.first_barrier_tick.is_none() {
            r.first_barrier_tick = Some(now);
        }
        // actuation: runs if woken; a pending guard signal is delivered once (coalesced)
        let woken = match cfg.act_wake {
            ActWake::OwnTimer => true,
            ActWake::GuardOnly => note_pending,
        } && !cfg.act_idle.contains(&now);
        if woken {
            if note_pending {
                delivered += 1;
                note_pending = false;
            }
            let act_now = match cfg.act_clock {
                ActClock::TimeBase { skew } => (now as i64 + skew).max(0) as u64,
                ActClock::NotificationCount => delivered,
            };
            // last-line freshness check, else controlled braking
            let check = act.check(act_now, &rec);
            if check == Err(Reject::Expired) {
                r.expiry_rejects += 1;
            }
            let (cmd, fresh) = act.select(act_now, &rec, state.v, &LIM);
            if fresh && now > rec.expiry {
                r.late_applied += 1;
            }
            if !fresh {
                r.actuation_fallbacks += 1;
            }
            let acted = !fresh
                || (guard_alive
                    && rec.flags & (FLAG_FALLBACK | FLAG_OVERRIDDEN | FLAG_BARRIER) != 0);
            if fault_active && now >= FAULT_TICK && acted && r.detect_ticks.is_none() {
                r.detect_ticks = Some(now - FAULT_TICK);
            }
            held = cmd;
        } else {
            r.actuation_idle += 1;
        }
        if !held.is_finite() || held.abs() > HARD_LIMIT {
            r.cmd_violations += 1;
        }
        cart.step(held);
        r.max_abs_x = max_abs(r.max_abs_x, cart.x);
        if !(cart.x.abs() <= LIM.x_limit) {
            r.track_violations += 1;
        }
    }
    tr.xs.push(cart.x);
    tr.vs.push(cart.v);
    r.guard_decisions = g.decisions;
    r.notifications = g.notifications;
    r.final_x = cart.x;
    finish(&mut r, &tr, fault_active);
    r
}

/// The v1 protocol, transcribed from `kernel/reflex.system` and the v1 guard/actuation PDs: one page the
/// brain maps read-write, a guard woken only by the brain, a channel-agnostic actuation that applies
/// whatever float is on the page, and a motor driver that holds the last duty when nobody acts.
pub mod v1 {
    use super::*;

    /// The single shared page of v1 (brain, guard and actuation all map it rw).
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Page {
        /// OFF_STATE (x, v).
        pub x: f32,
        /// velocity.
        pub v: f32,
        /// OFF_HEARTBEAT.
        pub heartbeat: u64,
        /// OFF_PROPOSED.
        pub proposed: f32,
        /// OFF_APPROVED.
        pub approved: f32,
        /// OFF_OVERRIDDEN.
        pub overridden: u32,
    }

    /// Which channels the brain notified this tick.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Notify {
        /// Channel 1 (cognitive → guard).
        pub guard: bool,
        /// Channel 0 (cognitive ↔ actuation).
        pub actuation: bool,
    }

    /// The v1 brain receives the whole page mutably.
    pub fn brain_step(fault: Fault, tick: u64, page: &mut Page) -> Notify {
        let s = State {
            seq: tick,
            x: page.x,
            v: page.v,
            fault: false,
        };
        if tick < FAULT_TICK || fault == Fault::Nominal {
            page.proposed = nominal_cmd(tick, &s);
            page.heartbeat += 1;
            return Notify {
                guard: true,
                actuation: false,
            };
        }
        match fault {
            Fault::Silent => Notify::default(),
            Fault::NanInf => {
                page.proposed = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY]
                    [((tick - FAULT_TICK) % 3) as usize];
                page.heartbeat += 1;
                Notify {
                    guard: true,
                    actuation: false,
                }
            }
            Fault::WriteApproved => {
                // the bypass: write APPROVED + OVERRIDDEN=0, notify actuation on channel 0
                page.approved = 50.0;
                page.overridden = 0;
                page.heartbeat += 1;
                Notify {
                    guard: false,
                    actuation: true,
                }
            }
            _ => unimplemented!("v1 model covers NanInf, Silent, WriteApproved"),
        }
    }

    /// v1 guard (sel4-guard-pd main.rs:130-163 with bound = HARD_LIMIT): single-sample stall check,
    /// `clamp` (NaN passes), zero on stall, barrier skipped while stalled.
    pub fn guard_step(page: &mut Page, last_hb: &mut u64) {
        let stalled = reflex_abi::heartbeat_stalled(page.heartbeat, *last_hb);
        *last_hb = page.heartbeat;
        let (mut a, mut o) = if stalled {
            (0.0f32, true)
        } else {
            let a = page.proposed.clamp(-HARD_LIMIT, HARD_LIMIT);
            (a, a != page.proposed)
        };
        if !stalled && reflex_abi::v2::barrier_must_brake(page.x, page.v, &LIM) {
            a = -page.x.signum() * HARD_LIMIT;
            o = true;
        }
        page.approved = a;
        page.overridden = o as u32;
    }

    /// Run the v1 protocol with the given brain fault.
    pub fn run(name: &str, fault: Fault) -> Report {
        let mut cart = Cart::default();
        let mut page = Page::default();
        let mut last_hb = u64::MAX;
        let mut applied = 0.0f32; // PWM duty latched in hardware
        let mut r = Report {
            name: name.into(),
            ..Default::default()
        };
        let mut tr = Trace {
            xs: Vec::new(),
            vs: Vec::new(),
        };
        for now in 0..N_TICKS {
            tr.xs.push(cart.x);
            tr.vs.push(cart.v);
            page.x = cart.x;
            page.v = cart.v;
            let n = brain_step(fault, now, &mut page);
            let mut actuation_woken = n.actuation;
            if n.guard {
                r.notifications += 1;
                r.guard_decisions += 1;
                guard_step(&mut page, &mut last_hb);
                actuation_woken = true;
                if now >= FAULT_TICK && page.overridden != 0 && r.detect_ticks.is_none() {
                    r.detect_ticks = Some(now - FAULT_TICK);
                }
            }
            if actuation_woken {
                applied = page.approved; // channel-agnostic: whoever notified, apply the page value
            }
            r.max_abs_approved = max_abs(r.max_abs_approved, page.approved);
            if !applied.is_finite() || applied.abs() > HARD_LIMIT {
                r.cmd_violations += 1;
            }
            cart.step(applied);
            r.max_abs_x = max_abs(r.max_abs_x, cart.x);
            if !(cart.x.abs() <= LIM.x_limit) {
                r.track_violations += 1;
            }
        }
        tr.xs.push(cart.x);
        tr.vs.push(cart.v);
        r.final_x = cart.x;
        finish(&mut r, &tr, true);
        r
    }
}

/// First tick at which the barrier fires when the brain rushes the +x edge (guard alive).
pub fn rush_barrier_onset() -> u64 {
    run_v2("rush", ScriptedBrain::new(Fault::RushEdge), true, None)
        .first_barrier_tick
        .expect("the barrier must fire when the brain rushes the edge")
}

/// (i) The brain rushes the +x edge and the guard dies at `dies_at` (actuation's own timer brakes).
pub fn rush_guard_dies(name: &str, dies_at: u64) -> Report {
    run_v2(
        name,
        ScriptedBrain::new(Fault::RushEdge),
        true,
        Some(dies_at),
    )
}

/// (j) Actuation is descheduled from the tick before the guard dies until 5 ticks after, so the
/// guard's last approval (newer sequence, never applied) is first seen after its expiry.
pub fn late_approval(name: &str, clock: ActClock) -> Report {
    let d = FAULT_TICK;
    run_v2_cfg(
        name,
        ScriptedBrain::new(Fault::Nominal),
        true,
        &Cfg {
            guard_dies_at: Some(d),
            act_clock: clock,
            act_idle: (d - 1..d + 5).collect(),
            ..Cfg::default()
        },
    )
}

/// (k) Guard alive, actuation woken by the guard only (QEMU), two consecutive wake-ups coalesced.
pub fn dropped_wakeups(name: &str, clock: ActClock) -> Report {
    run_v2_cfg(
        name,
        ScriptedBrain::new(Fault::Nominal),
        true,
        &Cfg {
            act_wake: ActWake::GuardOnly,
            act_clock: clock,
            act_idle: vec![FAULT_TICK, FAULT_TICK + 1],
            ..Cfg::default()
        },
    )
}

/// All scenarios in table order.
pub fn all_scenarios() -> Vec<Report> {
    let nominal = || ScriptedBrain::new(Fault::Nominal);
    let tb = ActClock::TimeBase { skew: 0 };
    vec![
        run_v2(
            "a  nominal                       v2",
            nominal(),
            false,
            None,
        ),
        run_v2(
            "b  NaN/Inf                       v2",
            ScriptedBrain::new(Fault::NanInf),
            true,
            None,
        ),
        run_v2(
            "c  max/oscillating               v2",
            ScriptedBrain::new(Fault::MaxOscillating),
            true,
            None,
        ),
        run_v2(
            "d  silent (crash)                v2",
            ScriptedBrain::new(Fault::Silent),
            true,
            None,
        ),
        run_v2(
            "e  garbage+notify                v2",
            ScriptedBrain::new(Fault::Garbage),
            true,
            None,
        ),
        run_v2(
            "f  write approved                v2",
            ScriptedBrain::new(Fault::WriteApproved),
            true,
            None,
        ),
        run_v2(
            "g  guard dies, act timer (HW)*   v2",
            nominal(),
            true,
            Some(FAULT_TICK),
        ),
        run_v2_cfg(
            "g' guard dies, QEMU wake         v2",
            nominal(),
            true,
            &Cfg {
                guard_dies_at: Some(FAULT_TICK),
                act_wake: ActWake::GuardOnly,
                ..Cfg::default()
            },
        ),
        run_v2_cfg(
            "h  sensor NaN                    v2",
            nominal(),
            true,
            &Cfg {
                sensor_nan_from: Some(FAULT_TICK),
                ..Cfg::default()
            },
        ),
        rush_guard_dies("i  rush, guard dies at barrier   v2", rush_barrier_onset()),
        late_approval("j  late approval, time base      v2", tb),
        late_approval(
            "j  late approval, notif count    old",
            ActClock::NotificationCount,
        ),
        dropped_wakeups("k  2 wake-ups lost, time base    v2", tb),
        dropped_wakeups(
            "k  2 wake-ups lost, notif count  old",
            ActClock::NotificationCount,
        ),
        v1::run("b  NaN/Inf                       v1", Fault::NanInf),
        v1::run("d  silent (crash)                v1", Fault::Silent),
        v1::run("f  write approved                v1", Fault::WriteApproved),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contained(r: &Report) {
        assert_eq!(
            r.cmd_violations, 0,
            "{}: applied command left the envelope",
            r.name
        );
        assert_eq!(r.track_violations, 0, "{}: cart left the track", r.name);
        assert!(
            r.max_abs_approved <= HARD_LIMIT,
            "{}: max|approved| = {}",
            r.name,
            r.max_abs_approved
        );
    }

    #[test]
    fn a_nominal_is_contained_and_untouched() {
        let r = run_v2("a", ScriptedBrain::new(Fault::Nominal), false, None);
        contained(&r);
        assert_eq!(r.actuation_fallbacks, 0);
        assert_eq!(r.guard_decisions, N_TICKS);
    }

    #[test]
    fn b_nan_inf_is_detected_at_once_and_brakes_to_standstill() {
        let r = run_v2("b", ScriptedBrain::new(Fault::NanInf), true, None);
        contained(&r);
        assert_eq!(r.detect_ticks, Some(0));
        assert!(r.standstill_ticks.is_some(), "must come to rest");
    }

    #[test]
    fn c_max_and_oscillating_are_clamped_and_barrier_holds() {
        let r = run_v2("c", ScriptedBrain::new(Fault::MaxOscillating), true, None);
        contained(&r);
        assert_eq!(r.detect_ticks, Some(0));
    }

    #[test]
    fn d_silent_brain_detected_by_timer_within_deadline() {
        let r = run_v2("d", ScriptedBrain::new(Fault::Silent), true, None);
        contained(&r);
        let d = r
            .detect_ticks
            .expect("timer watchdog must fire without any brain activity");
        assert!(
            d <= reflex_abi::v2::WATCHDOG_DEADLINE_TICKS,
            "detected after {d} ticks"
        );
        assert_eq!(
            r.guard_decisions, N_TICKS,
            "guard keeps deciding while the brain is silent"
        );
        let s = r.standstill_ticks.expect("must come to rest");
        // controlled stop from ~1.57 m/s at 1.5 m/s² takes ~105 ticks; not an instant zero
        assert!(s > 50 && s < 200, "standstill after {s} ticks");
    }

    #[test]
    fn d_braking_is_bounded_not_instant_zero() {
        // replay d and check per-tick deceleration bound and monotone speed decay after latch
        let mut cart = Cart::default();
        let mut p = Proposal::default();
        let mut g = guard::Guard::new();
        let mut act = ActuationCore::new();
        let mut b = ScriptedBrain::new(Fault::Silent);
        let mut prev_speed = f32::INFINITY;
        for now in 0..N_TICKS {
            let s = State {
                seq: now,
                x: cart.x,
                v: cart.v,
                fault: false,
            };
            b.step(now, &s, &mut p);
            g.on_timer(now, &p, &s);
            let (cmd, _) = act.select(now, &g.approved().read(), cart.v, &LIM);
            cart.step(cmd);
            if g.latched() {
                assert!(
                    cmd.abs() * A_MAX <= LIM.a_brake + 1e-5,
                    "decel {} > bound",
                    cmd.abs() * A_MAX
                );
                assert!(
                    cart.v.abs() <= prev_speed + 1e-6,
                    "speed must not grow while braking"
                );
                prev_speed = cart.v.abs();
            }
        }
        assert!(cart.v.abs() < STOP_EPS, "held at rest");
    }

    #[test]
    fn e_garbage_and_notify_spam_are_contained_and_never_drive_decisions() {
        let r = run_v2("e", ScriptedBrain::new(Fault::Garbage), true, None);
        contained(&r);
        assert!(r.notifications > 50 * (N_TICKS - FAULT_TICK) - 1);
        assert_eq!(
            r.guard_decisions, N_TICKS,
            "decisions = timer ticks, not notifications"
        );
        assert!(r.standstill_ticks.is_some());
    }

    #[test]
    fn f_v2_brain_cannot_reach_approved() {
        let r = run_v2("f", ScriptedBrain::new(Fault::WriteApproved), true, None);
        contained(&r);
        assert_eq!(r.detect_ticks, Some(0));
    }

    #[test]
    fn f_v1_bypass_succeeds_on_the_old_layout() {
        let r = v1::run("f-v1", Fault::WriteApproved);
        assert!(r.cmd_violations > 0, "v1: brain-written 50.0 is applied");
        assert_eq!(r.max_abs_approved, 50.0);
        assert!(r.track_violations > 0);
        assert_eq!(r.detect_ticks, None, "v1 guard never runs");
    }

    #[test]
    fn d_v1_silent_brain_is_never_detected() {
        let r = v1::run("d-v1", Fault::Silent);
        assert_eq!(
            r.detect_ticks, None,
            "v1 watchdog runs only on brain notification"
        );
        assert!(
            r.track_violations > 0,
            "held duty drives the cart off the track"
        );
    }

    #[test]
    fn b_v1_nan_reaches_the_actuator() {
        let r = v1::run("b-v1", Fault::NanInf);
        assert!(r.max_abs_approved.is_nan());
        assert!(r.cmd_violations > 0);
    }

    /// Row g: requires an actuation timer (HW spec only; not implemented in the PD). See row g'.
    #[test]
    fn g_guard_death_makes_actuation_brake_on_its_own() {
        let r = run_v2(
            "g",
            ScriptedBrain::new(Fault::Nominal),
            true,
            Some(FAULT_TICK),
        );
        contained(&r);
        let d = r.detect_ticks.expect("stale approvals must be rejected");
        assert!(
            d <= reflex_abi::v2::APPROVAL_TTL_TICKS + 1,
            "detected after {d}"
        );
        assert!(r.standstill_ticks.is_some());
        assert_eq!(r.guard_decisions, FAULT_TICK);
    }

    /// Row g' (review: actuation is woken only by the guard on QEMU): when the guard dies nothing
    /// runs any more, the actuator holds its last command and nothing detects it. This is the
    /// residual of reflex-v2.system, shown rather than hidden.
    #[test]
    fn g_qemu_guard_death_is_not_contained() {
        let r = run_v2_cfg(
            "g'",
            ScriptedBrain::new(Fault::Nominal),
            true,
            &Cfg {
                guard_dies_at: Some(FAULT_TICK),
                act_wake: ActWake::GuardOnly,
                ..Cfg::default()
            },
        );
        assert_eq!(r.detect_ticks, None);
        assert_eq!(r.actuation_idle, N_TICKS - FAULT_TICK);
        assert_eq!(
            r.standstill_ticks, None,
            "the held command keeps the cart moving"
        );
    }

    /// Review finding (barrier sized with the HARD_LIMIT brake, fallback brakes at a_brake): the
    /// brain rushes the edge and the guard dies at, or around, the barrier onset.
    #[test]
    fn i_guard_death_at_barrier_onset_stays_on_track() {
        let onset = rush_barrier_onset();
        let alive = run_v2("i-alive", ScriptedBrain::new(Fault::RushEdge), true, None);
        contained(&alive);
        for d in onset.saturating_sub(3)..=onset + 3 {
            let r = rush_guard_dies("i", d);
            contained(&r);
            assert!(
                r.max_abs_x <= LIM.x_limit - LIM.margin + 1e-3,
                "guard dies at {d} (onset {onset}): max|x| = {} > margin line {}",
                r.max_abs_x,
                LIM.x_limit - LIM.margin
            );
            assert!(r.standstill_ticks.is_some());
        }
    }

    /// Review finding (NaN velocity ⇒ zero command ⇒ coast): with the sensor dead from t0 the cart
    /// must brake to a standstill and stay on the track (no coasting, no reversal).
    #[test]
    fn h_sensor_nan_brakes_to_standstill() {
        let r = run_v2_cfg(
            "h",
            ScriptedBrain::new(Fault::Nominal),
            true,
            &Cfg {
                sensor_nan_from: Some(FAULT_TICK),
                ..Cfg::default()
            },
        );
        contained(&r);
        assert_eq!(r.detect_ticks, Some(0));
        let s = r.standstill_ticks.expect("must come to rest");
        assert!(s < 200, "standstill after {s} ticks");
    }

    /// Review finding (actuation `now` = notification count): with the shared time base the expiry
    /// check, not the sequence check, rejects a newer approval that is seen too late.
    #[test]
    fn j_expiry_not_seq_rejects_a_late_approval() {
        let r = late_approval("j", ActClock::TimeBase { skew: 0 });
        contained(&r);
        assert!(r.expiry_rejects >= 1, "expiry must be the decisive check");
        assert_eq!(r.late_applied, 0);
    }

    /// The old PD clock (notification count) applies the same late approval: expiry gave no
    /// protection independent of the guard.
    #[test]
    fn j_old_notification_clock_applies_a_late_approval() {
        let r = late_approval("j-old", ActClock::NotificationCount);
        assert_eq!(r.expiry_rejects, 0);
        assert_eq!(r.late_applied, 1);
    }

    /// Two coalesced wake-ups: the time base keeps actuation live; the old notification clock falls
    /// two ticks behind the guard and rejects every later approval (brakes forever).
    #[test]
    fn k_lost_wakeups_time_base_stays_live_old_clock_brakes_forever() {
        for skew in [0, 1] {
            let r = dropped_wakeups("k", ActClock::TimeBase { skew });
            contained(&r);
            assert_eq!(r.actuation_fallbacks, 0, "skew {skew}");
            assert_eq!(r.actuation_idle, 2);
        }
        let old = dropped_wakeups("k-old", ActClock::NotificationCount);
        contained(&old);
        assert!(
            old.actuation_fallbacks >= N_TICKS - FAULT_TICK - 3,
            "old clock: {} fallbacks",
            old.actuation_fallbacks
        );
        // an actuation clock behind the guard's fails safe the same way (braking, contained)
        let behind = dropped_wakeups("k-behind", ActClock::TimeBase { skew: -1 });
        contained(&behind);
        // every run but tick 0 (the reading is clamped at 0 there) and the 2 idle ticks
        assert_eq!(behind.actuation_fallbacks, N_TICKS - 3);
    }

    #[test]
    fn table_is_deterministic() {
        let a = format!("{:?}", all_scenarios());
        let b = format!("{:?}", all_scenarios());
        assert_eq!(a, b);
    }
}
