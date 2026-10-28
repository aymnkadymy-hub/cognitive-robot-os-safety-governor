//! # v2 protocol: least-privilege regions, timer-driven guard, sequenced approvals
//!
//! The v1 layout (`OFF_*` in the crate root) puts state, proposal and approval on **one** page that the
//! untrusted brain maps read-write. v2 splits it into single-writer regions (see
//! `kernel/v2/reflex-v2.system`, checked by `tools/capcheck`):
//!
//! | region      | writer     | readers                 | content                                         |
//! |-------------|------------|-------------------------|-------------------------------------------------|
//! | `proposal`  | cognitive  | guard                   | brain sequence, proposed command                |
//! | `state`     | actuation  | cognitive, guard        | sensor state, sensor-fault flag, cycle          |
//! | `approved`  | guard      | actuation               | approval sequence, command, flags, issue/expiry |
//! | `telemetry` | guard      | cognitive               | guard mode and counters (feedback to the brain) |
//!
//! Every record is framed by a sequence number at its start and a copy at its end (`*_SEQ` and
//! `*_SEQ_END`). The writer stores `SEQ`, then the payload, then `SEQ_END`; a reader accepts a record
//! only if both copies are equal. The guard is the highest-priority PD and can pre-empt a reader in
//! the middle of a read, so a torn record is rejected rather than half-applied.
//!
//! The pure decision logic lives here, free of seL4 plumbing, so the guard PD, the actuation PD and
//! the host protocol model (`sim/sil-protocol`) run the **same** code:
//! - [`sanitize`]: NaN/Inf-safe clamping. Any non-finite proposal is a fault, never a full-scale command.
//! - [`Watchdog`]: deadline of [`WATCHDOG_DEADLINE_TICKS`] guard **timer** ticks without brain progress.
//! - [`GuardCore`]: one guard decision per timer tick. The track-clearance barrier runs on every tick,
//!   including while stalled or latched; the fallback is active braking, not a zero command.
//! - [`ActuationCore`]: applies an approval only if it is fresh (newer sequence, not expired, intact,
//!   in the envelope); otherwise it brakes at a bounded deceleration to a standstill and holds.
// `!(x > 0.0)` is deliberate throughout: it is true for NaN, so every such check fails closed.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::{enforce_limit, HARD_LIMIT};

/// One page; every v2 region is exactly one page.
pub const PAGE: usize = 0x1000;

// ---- region `proposal` (cognitive rw, guard r) ----
/// Size of the `proposal` region.
pub const PROPOSAL_SIZE: usize = PAGE;
/// u64: brain sequence number (must strictly increase for the watchdog to see progress).
pub const P_OFF_SEQ: usize = 0;
/// f32: proposed command.
pub const P_OFF_CMD: usize = 8;
/// u64: copy of the brain sequence number, written last.
pub const P_OFF_SEQ_END: usize = 16;

// ---- region `state` (actuation rw, cognitive r, guard r) ----
/// Size of the `state` region.
pub const STATE_SIZE: usize = PAGE;
/// u64: actuation sequence number.
pub const S_OFF_SEQ: usize = 0;
/// [f32; 4]: body state, little-endian.
pub const S_OFF_STATE: usize = 8;
/// u32: non-zero if the last sensor read failed (never encoded as a "neutral" state).
pub const S_OFF_FAULT: usize = 24;
/// u32: control cycle number.
pub const S_OFF_CYCLE: usize = 28;
/// u64: copy of the actuation sequence number, written last.
pub const S_OFF_SEQ_END: usize = 32;

// ---- region `approved` (guard rw, actuation r) ----
/// Size of the `approved` region.
pub const APPROVED_SIZE: usize = PAGE;
/// u64: approval sequence number (strictly increasing, starts at 1).
pub const A_OFF_SEQ: usize = 0;
/// f32: approved command.
pub const A_OFF_CMD: usize = 8;
/// u32: `FLAG_*` bits.
pub const A_OFF_FLAGS: usize = 12;
/// u64: guard tick at which the approval was issued.
pub const A_OFF_ISSUED: usize = 16;
/// u64: last guard tick at which the approval may be applied.
pub const A_OFF_EXPIRY: usize = 24;
/// u64: copy of the approval sequence number, written last.
pub const A_OFF_SEQ_END: usize = 32;

// ---- region `telemetry` (guard rw, cognitive r) ----
/// Size of the `telemetry` region.
pub const TELEMETRY_SIZE: usize = PAGE;
/// u64: guard tick of the last decision.
pub const T_OFF_TICK: usize = 0;
/// u32: `FLAG_*` bits of the last decision.
pub const T_OFF_FLAGS: usize = 8;
/// u32: number of decisions in which the guard changed the proposal.
pub const T_OFF_OVERRIDES: usize = 12;

const _: () = assert!(P_OFF_SEQ_END + 8 <= PROPOSAL_SIZE);
const _: () = assert!(S_OFF_SEQ_END + 8 <= STATE_SIZE && S_OFF_STATE + 16 <= S_OFF_FAULT);
const _: () = assert!(A_OFF_SEQ_END + 8 <= APPROVED_SIZE && A_OFF_EXPIRY + 8 <= A_OFF_SEQ_END);
const _: () = assert!(T_OFF_OVERRIDES + 4 <= TELEMETRY_SIZE);

/// Guard timer period in microseconds of the host model (`sim/sil-protocol`, 10 ms). A PD image may
/// program another period (the cartpole PDs use 50 ms); the guard and actuation of one image must then
/// both pass **that** period to [`counter_to_tick`], or the guard sees several ticks per decision and
/// the watchdog deadline shrinks accordingly.
pub const TICK_PERIOD_US: u64 = 10_000;
/// Watchdog deadline: the brain is stalled after this many guard ticks without a new proposal.
pub const WATCHDOG_DEADLINE_TICKS: u64 = 3;
/// An approval issued at tick `t` may be applied up to tick `t + APPROVAL_TTL_TICKS`.
pub const APPROVAL_TTL_TICKS: u64 = 2;

/// Periods of full push the barrier assumes before braking starts: the approval of this period plus
/// up to [`APPROVAL_TTL_TICKS`] periods in which an approval issued now may still be applied.
pub const BARRIER_PUSH_PERIODS: u64 = 1 + APPROVAL_TTL_TICKS;

/// The guard changed the proposed command.
pub const FLAG_OVERRIDDEN: u32 = 1;
/// The command is the braking fallback (not derived from the proposal).
pub const FLAG_FALLBACK: u32 = 2;
/// The guard is latched in fallback until an explicit [`GuardCore::reset`].
pub const FLAG_LATCHED: u32 = 4;
/// The track-clearance barrier replaced the command.
pub const FLAG_BARRIER: u32 = 8;

/// NaN/Inf-safe clamping of a proposal to `[-bound, bound] ⊆ [-HARD_LIMIT, HARD_LIMIT]`.
///
/// Returns `None` for a non-finite proposal: that is a fault the caller must handle (v1's
/// `f32::clamp` passed NaN through, and `enforce_limit(+Inf)` returns a full-scale `HARD_LIMIT`).
/// A non-finite or negative `bound` tightens to 0. Otherwise returns `(approved, overridden)`.
pub fn sanitize(proposed: f32, bound: f32) -> Option<(f32, bool)> {
    if !proposed.is_finite() {
        return None;
    }
    let b = if bound.is_finite() && bound > 0.0 {
        if bound < HARD_LIMIT {
            bound
        } else {
            HARD_LIMIT
        }
    } else {
        0.0
    };
    let (c, clipped) = enforce_limit(proposed);
    let a = if c > b {
        b
    } else if c < -b {
        -b
    } else {
        c
    };
    Some((a, clipped || a != c))
}

/// Braking acceleration toward standstill: opposes `v`, magnitude at most `a_brake`, and on the last
/// step exactly `-v/dt`, so the body stops instead of chattering around zero. Returns 0 at rest and
/// for a non-finite input (a sensor fault is reported separately through the state fault flag).
pub fn brake_accel(v: f32, dt: f32, a_brake: f32) -> f32 {
    if !v.is_finite() || !(dt > 0.0) || !(a_brake > 0.0) {
        return 0.0;
    }
    let a = -v / dt;
    if a > a_brake {
        a_brake
    } else if a < -a_brake {
        -a_brake
    } else {
        a
    }
}

/// Physical limits the guard and actuation share (1-D track, command = acceleration / `accel_per_unit`).
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Track half-length: the edge is at `|x| = x_limit`.
    pub x_limit: f32,
    /// Safety margin kept from the edge.
    pub margin: f32,
    /// Acceleration produced by a command of 1.0 (so `HARD_LIMIT` is the strongest brake).
    pub accel_per_unit: f32,
    /// Deceleration used by the controlled-stop fallback (`<= accel_per_unit * HARD_LIMIT`).
    pub a_brake: f32,
    /// Control period in seconds.
    pub dt: f32,
}

impl Limits {
    /// Braking fallback expressed as a command (within the envelope).
    pub fn brake_cmd(&self, v: f32) -> f32 {
        enforce_limit(brake_accel(v, self.dt, self.a_brake) / self.accel_per_unit).0
    }
}

/// Track-clearance barrier: true if, assuming the worst case, the body could no longer stop before
/// the margin line `x_limit - margin` of either edge. See [`barrier_brake`].
pub fn barrier_must_brake(x: f32, v: f32, lim: &Limits) -> bool {
    barrier_brake(x, v, lim).is_some()
}

/// Barrier decision: `Some(full brake away from the threatened edge)` or `None`.
///
/// Worst case per edge: [`BARRIER_PUSH_PERIODS`] periods of full command toward that edge
/// (acceleration `accel_per_unit * HARD_LIMIT`), then braking at only `lim.a_brake`, the weakest
/// brake any fallback uses (the actuation fallback when the guard has died). Sizing the stop with the
/// guard's own full brake let a cart allowed at the boundary overrun the margin, and the track, once
/// the guard died. Both edges are checked whatever the sign of `x`: checking only the edge on the
/// side of `x` missed a cart crossing the centre already too fast to stop before the far edge.
/// Closed form (no loop, so the Kani harness needs no unwind bound), no `sqrt` (no_std): compares
/// `v² ≥ 2·a_brake·d`. Non-finite input returns `None`; [`GuardCore`] never passes one (it
/// substitutes its dead-reckoned estimate).
pub fn barrier_brake(x: f32, v: f32, lim: &Limits) -> Option<f32> {
    if !x.is_finite() || !v.is_finite() {
        return None;
    }
    let line = lim.x_limit - lim.margin;
    let plus = edge_threatened(line - x, v, lim);
    let minus = edge_threatened(line + x, -v, lim);
    if plus && (!minus || v >= 0.0) {
        Some(-HARD_LIMIT)
    } else if minus {
        Some(HARD_LIMIT)
    } else {
        None
    }
}

/// One edge: `room` = distance to its margin line, `toward` = velocity toward it.
fn edge_threatened(room: f32, toward: f32, lim: &Limits) -> bool {
    let a_push = lim.accel_per_unit * HARD_LIMIT;
    let k = BARRIER_PUSH_PERIODS as f32;
    // semi-implicit Euler over k periods: v_k = u + k·a·dt, travel = k·u·dt + a·dt²·k(k+1)/2
    let vn = toward + k * a_push * lim.dt;
    let push = k * toward * lim.dt + a_push * lim.dt * lim.dt * k * (k + 1.0) * 0.5;
    if vn <= 0.0 && push <= 0.0 {
        return false; // moving away faster than a full push can reverse
    }
    let d = room - push;
    d <= 0.0 || (vn > 0.0 && vn * vn >= 2.0 * lim.a_brake * d)
}

/// Timer-driven watchdog with an explicit deadline in guard ticks.
///
/// Progress = an intact proposal record (`seq == seq_end`) whose sequence is strictly greater than the
/// last one seen. A brain that crashes, hangs, replays an old record or writes torn records makes no
/// progress; because [`Watchdog::stalled`] is evaluated on the guard's own timer, it fires even if the
/// brain never notifies anyone.
#[derive(Clone, Copy, Debug)]
pub struct Watchdog {
    last_seq: u64,
    last_progress: u64,
    deadline: u64,
}

impl Watchdog {
    /// New watchdog at boot tick `now` (the brain must make progress within `deadline` ticks).
    pub const fn new(now: u64, deadline: u64) -> Self {
        Self {
            last_seq: 0,
            last_progress: now,
            deadline,
        }
    }

    /// Record the proposal seen at tick `now`; returns true if it is progress.
    pub fn observe(&mut self, now: u64, seq: u64, seq_end: u64) -> bool {
        if seq == seq_end && seq > self.last_seq {
            self.last_seq = seq;
            self.last_progress = now;
            true
        } else {
            false
        }
    }

    /// Stalled ⟺ at least `deadline` ticks without progress.
    pub fn stalled(&self, now: u64) -> bool {
        now.saturating_sub(self.last_progress) >= self.deadline
    }
}

/// What the guard reads from the `proposal` region.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProposalRead {
    /// Brain sequence number.
    pub seq: u64,
    /// Proposed command (untrusted: may be any bit pattern).
    pub cmd: f32,
    /// Copy of the sequence number.
    pub seq_end: u64,
}

/// What the guard reads from the `state` region (1-D projection used by the barrier and the fallback).
#[derive(Clone, Copy, Debug, Default)]
pub struct StateRead {
    /// Position along the track.
    pub x: f32,
    /// Velocity along the track.
    pub v: f32,
    /// Sensor fault reported by actuation.
    pub fault: bool,
}

/// One record of the `approved` region.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Approval {
    /// Approval sequence number.
    pub seq: u64,
    /// Approved command, always finite and in `[-HARD_LIMIT, HARD_LIMIT]`.
    pub cmd: f32,
    /// `FLAG_*` bits.
    pub flags: u32,
    /// Guard tick of issue.
    pub issued: u64,
    /// Last guard tick at which it may be applied.
    pub expiry: u64,
    /// Copy of `seq` (written last).
    pub seq_end: u64,
}

/// The guard decision, run once per guard **timer** tick (never on a brain notification).
#[derive(Clone, Copy, Debug)]
pub struct GuardCore {
    watchdog: Watchdog,
    seq: u64,
    latched: bool,
    last_cmd: f32,
    /// State estimate: the last finite reading, dead-reckoned with the issued commands while the
    /// sensor reads non-finite (so the fallback still brakes, and stops, without a sensor).
    est_x: f32,
    est_v: f32,
    last_out: f32,
}

impl GuardCore {
    /// New guard at boot tick `now`.
    pub const fn new(now: u64) -> Self {
        Self {
            watchdog: Watchdog::new(now, WATCHDOG_DEADLINE_TICKS),
            seq: 0,
            latched: false,
            last_cmd: 0.0,
            est_x: 0.0,
            est_v: 0.0,
            last_out: 0.0,
        }
    }

    /// Position/velocity the decision uses: the reading if finite, else the previous estimate advanced
    /// by one period under the last issued command. A runaway estimate saturates to a finite value.
    fn estimate(&mut self, s: &StateRead, lim: &Limits) -> (f32, f32) {
        if s.x.is_finite() && s.v.is_finite() {
            self.est_x = s.x;
            self.est_v = s.v;
        } else {
            let v = self.est_v + self.last_out * lim.accel_per_unit * lim.dt;
            let x = self.est_x + v * lim.dt;
            if v.is_finite() && x.is_finite() {
                self.est_v = v;
                self.est_x = x;
            }
        }
        (self.est_x, self.est_v)
    }

    /// True once a fault latched the braking fallback.
    pub fn latched(&self) -> bool {
        self.latched
    }

    /// Explicit operator reset of the latch (the brain cannot trigger it: it has no path to call it).
    pub fn reset(&mut self, now: u64) {
        self.latched = false;
        self.last_cmd = 0.0;
        let last_seq = self.watchdog.last_seq;
        self.watchdog = Watchdog::new(now, WATCHDOG_DEADLINE_TICKS);
        self.watchdog.last_seq = last_seq;
    }

    /// One decision at timer tick `now`.
    ///
    /// - Brain progress with a finite command: the command is clamped to `bound` (learned bound,
    ///   itself tightened to `HARD_LIMIT`).
    /// - Non-finite proposal, missed watchdog deadline or sensor fault: latch the braking fallback.
    /// - The clearance barrier is evaluated on **every** tick, latched or not.
    pub fn tick(
        &mut self,
        now: u64,
        p: ProposalRead,
        s: StateRead,
        bound: f32,
        lim: &Limits,
    ) -> Approval {
        if self.watchdog.observe(now, p.seq, p.seq_end) {
            if p.cmd.is_finite() {
                self.last_cmd = p.cmd;
            } else {
                self.latched = true;
            }
        }
        if self.watchdog.stalled(now) || s.fault || !s.x.is_finite() || !s.v.is_finite() {
            self.latched = true;
        }
        // a sensor fault must not turn the brake into a zero command (coasting)
        let (x, v) = self.estimate(&s, lim);
        let mut flags = 0u32;
        let mut cmd = if self.latched {
            flags |= FLAG_FALLBACK | FLAG_LATCHED | FLAG_OVERRIDDEN;
            lim.brake_cmd(v)
        } else {
            match sanitize(self.last_cmd, bound) {
                Some((a, o)) => {
                    if o {
                        flags |= FLAG_OVERRIDDEN;
                    }
                    a
                }
                None => {
                    // unreachable: last_cmd is finite; kept total for the proof harness
                    flags |= FLAG_FALLBACK | FLAG_OVERRIDDEN;
                    lim.brake_cmd(v)
                }
            }
        };
        if let Some(b) = barrier_brake(x, v, lim) {
            cmd = b;
            flags |= FLAG_BARRIER | FLAG_OVERRIDDEN;
        }
        let cmd = enforce_limit(cmd).0;
        self.last_out = cmd;
        self.seq += 1;
        Approval {
            seq: self.seq,
            cmd,
            flags,
            issued: now,
            expiry: now.saturating_add(APPROVAL_TTL_TICKS),
            seq_end: self.seq,
        }
    }
}

/// Shared time base: a free-running hardware counter (`count` at `freq_hz`) quantised to periods of
/// `period_us`. The guard and actuation PDs both read the **same** counter (ARM generic timer
/// `CNTVCT_EL0` on QEMU virt and on the Cortex-A72 of the BCM2711), so `issued`/`expiry` written by
/// the guard and `now` read by actuation are in one time base, independent of how many notifications
/// were delivered. `period_us` must be the period the guard timer is actually programmed with.
/// A zero frequency or period degrades to one tick per count (time runs fast, so the watchdog and the
/// expiry check fire early: fail-safe).
pub fn counter_to_tick(count: u64, freq_hz: u64, period_us: u64) -> u64 {
    let per = (freq_hz as u128 * period_us as u128) / 1_000_000;
    let per = if per == 0 { 1 } else { per };
    (count as u128 / per) as u64
}

/// Why actuation rejected an approval record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    /// `seq != seq_end`: a write was in progress (or the record was corrupted).
    Torn,
    /// Sequence not newer than the last applied one: a replay or no new approval.
    Replay,
    /// Issued after `now`: the clocks disagree; fail safe.
    Early,
    /// `now > expiry`: the approval is too old to apply.
    Expired,
    /// Non-finite or outside `[-HARD_LIMIT, HARD_LIMIT]`.
    BadCmd,
}

/// Actuation-side acceptance of approvals (last line of defence, applied before the actuator).
#[derive(Clone, Copy, Debug, Default)]
pub struct ActuationCore {
    last_seq: u64,
    /// Velocity estimate: the last finite reading, dead-reckoned with the applied commands while the
    /// sensor reads non-finite.
    est_v: f32,
    last_out: f32,
}

impl ActuationCore {
    /// New actuation core (no approval applied yet).
    pub const fn new() -> Self {
        Self {
            last_seq: 0,
            est_v: 0.0,
            last_out: 0.0,
        }
    }

    /// Classify a record at `now` (in the shared time base, see [`counter_to_tick`]). Checked in this
    /// order: torn, replay, early, expired, bad command.
    pub fn check(&self, now: u64, a: &Approval) -> Result<(), Reject> {
        if a.seq != a.seq_end {
            Err(Reject::Torn)
        } else if a.seq <= self.last_seq {
            Err(Reject::Replay)
        } else if a.issued > now {
            Err(Reject::Early)
        } else if now > a.expiry {
            Err(Reject::Expired)
        } else if !(a.cmd.is_finite() && a.cmd >= -HARD_LIMIT && a.cmd <= HARD_LIMIT) {
            Err(Reject::BadCmd)
        } else {
            Ok(())
        }
    }

    /// Fresh ⟺ intact record, sequence strictly newer than the last applied, issued no later than
    /// `now`, not expired, and a finite command inside the envelope.
    pub fn is_fresh(&self, now: u64, a: &Approval) -> bool {
        self.check(now, a).is_ok()
    }

    /// The command to apply at tick `now`: the approval if fresh, otherwise the braking fallback for
    /// velocity `v` (controlled stop at `lim.a_brake`, then hold at rest). A non-finite `v` (sensor
    /// fault) is replaced by the previous estimate advanced under the last applied command, so the
    /// fallback still brakes and ends at rest. Returns `(command, fresh)`.
    pub fn select(&mut self, now: u64, a: &Approval, v: f32, lim: &Limits) -> (f32, bool) {
        if v.is_finite() {
            self.est_v = v;
        } else {
            let e = self.est_v + self.last_out * lim.accel_per_unit * lim.dt;
            if e.is_finite() {
                self.est_v = e;
            }
        }
        let out = if self.is_fresh(now, a) {
            self.last_seq = a.seq;
            (a.cmd, true)
        } else {
            (lim.brake_cmd(self.est_v), false)
        };
        self.last_out = out.0;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIM: Limits = Limits {
        x_limit: 2.4,
        margin: 0.1,
        accel_per_unit: 2.0,
        a_brake: 1.5,
        dt: 0.01,
    };

    fn prop(seq: u64, cmd: f32) -> ProposalRead {
        ProposalRead {
            seq,
            cmd,
            seq_end: seq,
        }
    }
    fn st(x: f32, v: f32) -> StateRead {
        StateRead { x, v, fault: false }
    }

    // ---- regression tests for the audit findings (each fails on the v1 guard/actuation logic) ----

    /// guard-nan-passthrough-kani-off-path: v1 `proposed.clamp(-b, b)` approved NaN.
    #[test]
    fn nan_proposal_is_never_approved_and_latches_braking() {
        let mut g = GuardCore::new(0);
        let a = g.tick(1, prop(1, f32::NAN), st(0.0, 0.5), 1.0, &LIM);
        assert!(a.cmd.is_finite());
        assert!(a.flags & FLAG_FALLBACK != 0 && g.latched());
        assert!(
            a.cmd < 0.0,
            "fallback must brake against v>0, got {}",
            a.cmd
        );
    }

    /// v1 `enforce_limit(+Inf)` = full-scale `HARD_LIMIT`; v2 treats Inf as a fault.
    #[test]
    fn inf_proposal_is_a_fault_not_full_scale() {
        assert_eq!(sanitize(f32::INFINITY, 1.0), None);
        assert_eq!(sanitize(f32::NEG_INFINITY, 1.0), None);
        let mut g = GuardCore::new(0);
        let a = g.tick(1, prop(1, f32::INFINITY), st(0.0, 0.0), 1.0, &LIM);
        assert_eq!(a.cmd, 0.0);
        assert!(g.latched());
    }

    /// stall-skips-barrier + zero-is-not-safe-stop: stalled and moving fast toward the edge ⇒ brake.
    /// v1 returned 0 (coast) and skipped the barrier while stalled.
    #[test]
    fn stalled_and_approaching_edge_brakes() {
        let mut g = GuardCore::new(0);
        let _ = g.tick(1, prop(1, 0.5), st(1.0, 1.0), 1.0, &LIM);
        let a = g.tick(
            1 + WATCHDOG_DEADLINE_TICKS,
            prop(1, 0.5),
            st(2.0, 2.0),
            1.0,
            &LIM,
        );
        assert_eq!(a.cmd, -HARD_LIMIT, "barrier must stay active while stalled");
        assert!(g.latched() && a.flags & FLAG_BARRIER != 0);
    }

    /// zero-is-not-safe-stop: stalled while moving (far from the edge) ⇒ a braking command, not 0.
    #[test]
    fn stalled_fallback_brakes_instead_of_zero() {
        let mut g = GuardCore::new(0);
        let _ = g.tick(1, prop(1, 0.2), st(0.0, 0.6), 1.0, &LIM);
        let a = g.tick(
            1 + WATCHDOG_DEADLINE_TICKS,
            prop(1, 0.2),
            st(0.0, 0.6),
            1.0,
            &LIM,
        );
        assert!(
            (a.cmd - (-LIM.a_brake / LIM.accel_per_unit)).abs() < 1e-6,
            "got {}",
            a.cmd
        );
        assert!(a.flags & FLAG_FALLBACK != 0);
    }

    /// watchdog-deadline-unused: v1 tripped on one unchanged sample; v2 waits the deadline.
    #[test]
    fn watchdog_uses_deadline_in_ticks() {
        let mut g = GuardCore::new(0);
        let _ = g.tick(1, prop(1, 0.1), st(0.0, 0.0), 1.0, &LIM);
        let a = g.tick(2, prop(1, 0.1), st(0.0, 0.0), 1.0, &LIM); // one missed proposal: jitter
        assert_eq!(a.cmd, 0.1, "one missed proposal must not trip the watchdog");
        assert!(!g.latched() && a.flags & FLAG_FALLBACK == 0);
        let _ = g.tick(3, prop(1, 0.1), st(0.0, 0.0), 1.0, &LIM);
        let a = g.tick(4, prop(1, 0.1), st(0.0, 0.0), 1.0, &LIM);
        assert!(g.latched() && a.flags & FLAG_LATCHED != 0);
    }

    /// watchdog-has-no-time-source: a brain that never writes anything is detected by time alone.
    #[test]
    fn silent_brain_detected_by_timer_alone() {
        let mut w = Watchdog::new(0, WATCHDOG_DEADLINE_TICKS);
        assert!(!w.stalled(2));
        assert!(w.stalled(3));
        // replayed and torn records are not progress
        assert!(w.observe(4, 7, 7));
        assert!(!w.observe(5, 7, 7));
        assert!(!w.observe(5, 9, 8));
        assert!(w.stalled(4 + WATCHDOG_DEADLINE_TICKS));
    }

    /// brain-bypasses-guard-via-channel0: actuation rejects replayed, torn, expired and out-of-envelope
    /// records (v1 actuation applied whatever float was on the page).
    #[test]
    fn actuation_rejects_stale_torn_expired_and_bad_records() {
        let mut act = ActuationCore::new();
        let good = Approval {
            seq: 1,
            cmd: 0.5,
            flags: 0,
            issued: 10,
            expiry: 12,
            seq_end: 1,
        };
        assert_eq!(act.select(10, &good, 0.0, &LIM), (0.5, true));
        assert!(!act.is_fresh(11, &good), "replay");
        let torn = Approval {
            seq: 2,
            seq_end: 1,
            ..good
        };
        assert!(!act.is_fresh(11, &torn));
        let expired = Approval {
            seq: 2,
            seq_end: 2,
            ..good
        };
        assert!(!act.is_fresh(13, &expired));
        let huge = Approval {
            seq: 2,
            seq_end: 2,
            cmd: 50.0,
            ..good
        };
        assert!(!act.is_fresh(11, &huge));
        let nan = Approval {
            seq: 2,
            seq_end: 2,
            cmd: f32::NAN,
            ..good
        };
        let (c, fresh) = act.select(11, &nan, 1.0, &LIM);
        assert!(!fresh && c < 0.0, "non-fresh ⇒ braking against v");
    }

    #[test]
    fn brake_is_bounded_and_ends_at_rest() {
        let mut v = 1.0f32;
        for _ in 0..200 {
            let a = brake_accel(v, LIM.dt, LIM.a_brake);
            assert!(a.abs() <= LIM.a_brake + 1e-6);
            v += a * LIM.dt;
        }
        assert!(v.abs() < 1e-6);
        assert_eq!(brake_accel(0.0, LIM.dt, LIM.a_brake), 0.0);
        assert_eq!(brake_accel(f32::NAN, LIM.dt, LIM.a_brake), 0.0);
    }

    #[test]
    fn sensor_fault_latches() {
        let mut g = GuardCore::new(0);
        let a = g.tick(
            1,
            prop(1, 0.3),
            StateRead {
                x: 0.0,
                v: 0.2,
                fault: true,
            },
            1.0,
            &LIM,
        );
        assert!(a.cmd < 0.0, "sensor fault must brake, got {}", a.cmd);
        assert!(g.latched() && a.flags & FLAG_FALLBACK != 0);
        g.reset(2);
        let a = g.tick(3, prop(2, 0.3), st(0.0, 0.0), 1.0, &LIM);
        assert!(!g.latched() && a.cmd == 0.3);
    }

    #[test]
    fn approvals_are_monotone_and_expire() {
        let mut g = GuardCore::new(0);
        let a1 = g.tick(1, prop(1, 0.1), st(0.0, 0.0), 1.0, &LIM);
        let a2 = g.tick(2, prop(2, 0.1), st(0.0, 0.0), 1.0, &LIM);
        assert!(a2.seq > a1.seq && a1.seq == a1.seq_end);
        assert_eq!(a2.expiry, 2 + APPROVAL_TTL_TICKS);
    }

    /// PD limits (`sel4-guard-pd` / `sel4-actuation-pd`: 50 ms period, 0.5 m margin).
    const PD_LIM: Limits = Limits {
        x_limit: 2.4,
        margin: 0.5,
        accel_per_unit: 2.0,
        a_brake: 1.5,
        dt: 0.05,
    };

    /// Push at +HARD_LIMIT from `(x0, v0)` until the barrier first fires, keep pushing for `late`
    /// more periods (approvals applied late), then brake at `a_brake` only (the actuation fallback
    /// after the guard died). Returns the maximum position reached.
    fn rush_then_fallback(lim: &Limits, x0: f32, v0: f32, late: u64) -> f32 {
        let (mut x, mut v, mut max_x) = (x0, v0, x0);
        let mut fired: Option<u64> = None;
        for k in 0..100_000u64 {
            if fired.is_none() && barrier_must_brake(x, v, lim) {
                fired = Some(k);
            }
            let cmd = match fired {
                Some(f) if k >= f + late => lim.brake_cmd(v),
                _ => HARD_LIMIT,
            };
            v += cmd * lim.accel_per_unit * lim.dt;
            x += v * lim.dt;
            max_x = max_x.max(x);
            if fired.is_some() && v.abs() < 1e-6 {
                break;
            }
        }
        max_x
    }

    /// Review finding (barrier sized with the full HARD_LIMIT brake): if the guard dies at barrier
    /// onset, actuation brakes only at `a_brake`; the cart must still stop before the margin line,
    /// also when the last push approval is applied late (up to APPROVAL_TTL_TICKS periods).
    #[test]
    fn barrier_leaves_room_for_the_weakest_fallback_brake() {
        for lim in [LIM, PD_LIM] {
            for (x0, v0) in [(0.0, 0.0), (0.0, 1.5), (-1.0, 0.5)] {
                for late in [0, APPROVAL_TTL_TICKS] {
                    let m = rush_then_fallback(&lim, x0, v0, late);
                    assert!(
                        m <= lim.x_limit - lim.margin + 1e-4,
                        "dt {} margin {} start ({x0},{v0}) late {late}: max x {m} > {}",
                        lim.dt,
                        lim.margin,
                        lim.x_limit - lim.margin
                    );
                }
            }
        }
    }

    /// Found while testing the barrier fix: v1/v2 checked only the edge on the side of `x`, so a cart
    /// just left of centre moving fast to the right was never braked for the right edge (and would
    /// have been pushed toward it by the `x < 0 ⇒ +HARD_LIMIT` direction).
    #[test]
    fn barrier_checks_the_edge_ahead_not_the_side_of_x() {
        let mut g = GuardCore::new(0);
        let a = g.tick(1, prop(1, 1.0), st(-0.05, 2.6), 1.0, &PD_LIM);
        assert_eq!(a.cmd, -HARD_LIMIT, "must brake away from the +x edge");
        assert!(a.flags & FLAG_BARRIER != 0);
        assert_eq!(barrier_brake(0.05, -2.6, &PD_LIM), Some(HARD_LIMIT));
        assert_eq!(barrier_brake(0.0, 0.0, &PD_LIM), None);
    }

    /// Review finding (NaN velocity ⇒ brake_cmd(NaN) = 0 ⇒ coast): a sensor fault after a finite v > 0
    /// must still brake against the motion.
    #[test]
    fn sensor_nan_velocity_after_motion_still_brakes() {
        let mut g = GuardCore::new(0);
        let _ = g.tick(1, prop(1, 0.3), st(0.0, 0.6), 1.0, &LIM);
        let a = g.tick(
            2,
            prop(2, 0.3),
            StateRead {
                x: 0.0,
                v: f32::NAN,
                fault: true,
            },
            1.0,
            &LIM,
        );
        assert!(g.latched());
        assert!(a.cmd < 0.0, "NaN v after v=0.6 must brake, got {}", a.cmd);
    }

    /// The braking under a dead sensor ends at rest and does not reverse (a plain "brake against the
    /// last finite v" would keep pushing backwards forever).
    #[test]
    fn sensor_nan_braking_stops_without_reversing() {
        let mut g = GuardCore::new(0);
        let (mut x, mut v) = (0.0f32, 0.6f32);
        let _ = g.tick(1, prop(1, 0.0), st(x, v), 1.0, &LIM);
        for now in 2..500u64 {
            let a = g.tick(
                now,
                prop(1, 0.0),
                StateRead {
                    x: f32::NAN,
                    v: f32::INFINITY,
                    fault: true,
                },
                1.0,
                &LIM,
            );
            v += a.cmd * LIM.accel_per_unit * LIM.dt;
            x += v * LIM.dt;
            assert!(v > -1e-5, "reversed at tick {now}: v = {v}");
        }
        assert!(v.abs() < 1e-5, "must stop, v = {v}");
        assert!(x < 0.2, "x = {x}");
    }

    /// Same for the actuation fallback (stale approvals + NaN velocity reading).
    #[test]
    fn actuation_brakes_on_nan_velocity_after_motion() {
        let mut act = ActuationCore::new();
        let none = Approval::default();
        let (mut v, mut prev) = (0.6f32, f32::INFINITY);
        let (c, fresh) = act.select(1, &none, v, &LIM);
        assert!(!fresh && c < 0.0);
        v += c * LIM.accel_per_unit * LIM.dt;
        for now in 2..500u64 {
            let (c, _) = act.select(now, &none, f32::NAN, &LIM);
            if now == 2 {
                assert!(c < 0.0, "NaN v after v>0 must brake, got {c}");
            }
            v += c * LIM.accel_per_unit * LIM.dt;
            assert!(v > -1e-5 && v <= prev + 1e-6, "tick {now}: v = {v}");
            prev = v;
        }
        assert!(v.abs() < 1e-5, "must stop, v = {v}");
    }

    /// Review finding (actuation `now` = notification count): the expiry check is what rejects a
    /// newer-but-late approval, and the shared time base is quantised by the programmed period.
    #[test]
    fn expiry_rejects_a_newer_but_late_approval() {
        let act = ActuationCore::new();
        let late = Approval {
            seq: 5,
            cmd: 0.5,
            flags: 0,
            issued: 10,
            expiry: 10 + APPROVAL_TTL_TICKS,
            seq_end: 5,
        };
        assert_eq!(act.check(10 + APPROVAL_TTL_TICKS, &late), Ok(()));
        assert_eq!(
            act.check(11 + APPROVAL_TTL_TICKS, &late),
            Err(Reject::Expired)
        );
        assert_eq!(act.check(9, &late), Err(Reject::Early));
        // 62.5 MHz counter (QEMU virt), 50 ms period: 3_125_000 counts per tick
        assert_eq!(counter_to_tick(3_125_000 * 7 + 5, 62_500_000, 50_000), 7);
        // 54 MHz (BCM2711 generic timer), 10 ms period
        assert_eq!(counter_to_tick(540_000 * 3, 54_000_000, 10_000), 3);
        // degenerate frequency: time runs fast (fail-safe), never stops
        assert_eq!(counter_to_tick(42, 0, 50_000), 42);
    }

    #[test]
    fn learned_bound_tightens_and_nan_bound_stops() {
        assert_eq!(sanitize(0.9, 0.5), Some((0.5, true)));
        assert_eq!(sanitize(0.4, 0.5), Some((0.4, false)));
        assert_eq!(sanitize(0.4, f32::NAN), Some((0.0, true)));
        assert_eq!(sanitize(0.4, 7.0), Some((0.4, false)));
        assert_eq!(sanitize(9.0, 7.0), Some((HARD_LIMIT, true)));
    }
}

#[cfg(test)]
mod proptests {
    use super::*;
    use proptest::prelude::*;

    const LIM: Limits = Limits {
        x_limit: 2.4,
        margin: 0.1,
        accel_per_unit: 2.0,
        a_brake: 1.5,
        dt: 0.01,
    };

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4096))]
        /// Containment of the actual guard decision: for any proposal bits, state and bound, the approval
        /// is finite and inside the envelope.
        #[test]
        fn guard_tick_output_always_within_envelope(
            bits in any::<u32>(), seq in any::<u64>(), seq_end in any::<u64>(),
            x in proptest::num::f32::ANY, v in proptest::num::f32::ANY, bound in proptest::num::f32::ANY,
            now in 0u64..1_000_000,
        ) {
            let mut g = GuardCore::new(0);
            let a = g.tick(now, ProposalRead { seq, cmd: f32::from_bits(bits), seq_end }, StateRead { x, v, fault: false }, bound, &LIM);
            prop_assert!(a.cmd.is_finite());
            prop_assert!((-HARD_LIMIT..=HARD_LIMIT).contains(&a.cmd));
        }

        /// Whatever record actuation is handed, the applied command is finite and in the envelope.
        #[test]
        fn actuation_output_always_within_envelope(
            bits in any::<u32>(), seq in any::<u64>(), seq_end in any::<u64>(), issued in any::<u64>(),
            expiry in any::<u64>(), now in any::<u64>(), v in proptest::num::f32::ANY,
        ) {
            let mut act = ActuationCore::new();
            let a = Approval { seq, cmd: f32::from_bits(bits), flags: 0, issued, expiry, seq_end };
            let (c, _) = act.select(now, &a, v, &LIM);
            prop_assert!(c.is_finite());
            prop_assert!((-HARD_LIMIT..=HARD_LIMIT).contains(&c));
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proof: the deployed guard decision (`GuardCore::tick`, called by the v2 guard PD) never emits a
    /// non-finite or out-of-envelope command, for any symbolic proposal, state and bound.
    #[kani::proof]
    fn proof_guard_tick_within_envelope() {
        let lim = Limits {
            x_limit: 2.4,
            margin: 0.1,
            accel_per_unit: 2.0,
            a_brake: 1.5,
            dt: 0.01,
        };
        let mut g = GuardCore::new(0);
        let p = ProposalRead {
            seq: kani::any(),
            cmd: kani::any(),
            seq_end: kani::any(),
        };
        let s = StateRead {
            x: kani::any(),
            v: kani::any(),
            fault: kani::any(),
        };
        let now: u64 = kani::any();
        let a = g.tick(now, p, s, kani::any(), &lim);
        assert!(!a.cmd.is_nan());
        assert!(a.cmd >= -HARD_LIMIT && a.cmd <= HARD_LIMIT);
    }
}
