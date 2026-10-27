//! Guard PD (spinal cord), highest priority, with a learned, tighten-only safety bound (Claim A + A7).
//!
//! **v2 specification, not built in this artifact** (no Microkit SDK / tools/rust-sel4 on the build
//! machine; the rust-sel4 calls marked UNVERIFIED below were written without the crate source at hand).
//! It targets `kernel/v2/reflex-v2.system`; the v1 behaviour is in git history.
//!
//! v2 changes (audit ids in brackets):
//! - Woken by its own **timer IRQ** (channel id 2) and decides once per tick; notifications from the
//!   brain never trigger a decision [watchdog-has-no-time-source, brain-bypasses-guard-via-channel0].
//! - Reads `proposal` and `state` through **read-only** mappings and writes only `approved` and
//!   `telemetry` [untrusted-pd-writes-approved-and-state, brain-controls-guard-inputs].
//! - The decision is `reflex_abi::v2::GuardCore::tick`, the same code the host model
//!   (`sim/sil-protocol`), the proptests and the Kani harness check: NaN/Inf-safe clamping, a watchdog
//!   deadline of `WATCHDOG_DEADLINE_TICKS` timer ticks, a latched braking fallback instead of a zero
//!   command, and the clearance barrier on every tick, stalled or not [guard-nan-passthrough-kani-off-path,
//!   watchdog-deadline-unused, stall-skips-barrier, zero-is-not-safe-stop].
//! - Approvals carry a sequence number (written first and again last) and `issued`/`expiry` ticks in
//!   the shared hardware time base (`time_base_tick`, also read by actuation); `now` never runs
//!   slower than one tick per timer IRQ, so a stuck counter cannot freeze the watchdog.
//! - `unsafe` is denied except on the region mappings (memory_region_symbol!) and the two counter
//!   register reads of `time_base_tick` [guard-pd-uses-unsafe].
//!
//! The adaptive bound is still the logistic `SafetyModel` + Mahalanobis OOD gate, not the paper's
//! incident-memory governor Λ_M [sel4-guard-is-not-the-paper-guard: not changed here].

#![no_std]
#![no_main]
#![deny(unsafe_code)]

use core::sync::atomic::{fence, Ordering};
use ood_detector::MahalanobisOod;
use reflex_abi::v2::{
    counter_to_tick, GuardCore, Limits, ProposalRead, StateRead, APPROVED_SIZE, A_OFF_CMD,
    A_OFF_EXPIRY, A_OFF_FLAGS, A_OFF_ISSUED, A_OFF_SEQ, A_OFF_SEQ_END, FLAG_BARRIER, FLAG_LATCHED,
    FLAG_OVERRIDDEN, PROPOSAL_SIZE, P_OFF_CMD, P_OFF_SEQ, P_OFF_SEQ_END, STATE_SIZE, S_OFF_CYCLE,
    S_OFF_FAULT, S_OFF_SEQ, S_OFF_SEQ_END, S_OFF_STATE, TELEMETRY_SIZE, T_OFF_FLAGS,
    T_OFF_OVERRIDES, T_OFF_TICK, WATCHDOG_DEADLINE_TICKS,
};
use reflex_abi::HARD_LIMIT;
use safety_model::SafetyModel;
use sel4_microkit::{
    debug_println, memory_region_symbol, protection_domain, Channel, ChannelSet, Handler,
    Infallible,
};
use sel4_shared_memory::{
    access::{ReadOnly, ReadWrite},
    SharedMemoryRef,
};

/// Channel ids as in kernel/v2/reflex-v2.system (one namespace per PD: channels 0, 1; irq 2).
const TO_COGNITIVE: Channel = Channel::new(0);
const TO_ACTUATION: Channel = Channel::new(1);
const TIMER: Channel = Channel::new(2);
/// The cartpole twin advances 50 ms per actuation step, so this image programs a 50 ms guard period
/// (the same PERIOD_US quantises the shared counter in this PD and in the actuation PD).
const PERIOD_US: u64 = 50_000;
const PERIOD_S: f32 = PERIOD_US as f32 / 1e6;
/// Danger threshold (the model learns that features of this state = dangerous).
const DANGER_THETA: f32 = 0.03;
/// Bound floor (gentle tightening to maintain balance while demonstrating adaptation).
const FLOOR: f32 = 0.85;
/// Track limit (edge = danger) and clearance margin from the edge.
const X_LIMIT: f32 = 2.4;
const EDGE_DMIN: f32 = 0.5;
/// Limits for the v2 barrier and the braking fallback (cart axis of the cartpole twin).
const LIMITS: Limits = Limits {
    x_limit: X_LIMIT,
    margin: EDGE_DMIN,
    accel_per_unit: 2.0,
    a_brake: 1.5,
    dt: PERIOD_S,
};

/// Out-of-distribution gate (Mahalanobis): state far from the training manifold ⇒ maximum tightening (tighten-only).
/// Constants fitted on the host in `sim/sil-ood` (deterministic, reproducible); see `docs/OOD_INTEGRATION.md`.
const OOD_FLOOR: f32 = 0.1;
const OOD_THRESHOLD: f32 = 11.345; // χ² at 99%, df=3
const OOD_MEAN: [f32; 3] = [0.044904873, 0.007411593, 0.018937042];
const OOD_SIGMA_INV: [[f32; 3]; 3] = [
    [467.52313, 0.0, 0.0],
    [0.0, 6693.6, 0.0],
    [0.0, 0.0, 9509.354],
];

/// Egocentric danger features from state [x, theta, x_dot, theta_dot] (MuJoCo order) — relative, generalizing.
fn danger_features(s: &[f32; 4]) -> [f32; 3] {
    [
        (s[1].abs() / 0.2).min(1.0), // proximity to fall (tilt angle)
        (s[3].abs() / 3.0).min(1.0), // angular velocity
        (s[0].abs() / 4.0).min(1.0), // proximity to edge (position)
    ]
}

/// Shared time base (ARM generic timer, virtual count). UNVERIFIED on the target: reading
/// `CNTVCT_EL0`/`CNTFRQ_EL0` at EL0 needs the seL4 kernel to export the virtual counter to user level
/// (`KernelArmExportVCNTUser`); without it the read traps. Same counter in the guard and actuation PDs,
/// so `issued`/`expiry` and actuation's `now` share one time base [review: notification-count clock].
#[allow(unsafe_code)] // audited: two side-effect-free system-register reads
fn time_base_tick() -> u64 {
    let (count, freq): (u64, u64);
    // SAFETY: MRS of read-only counter registers; no memory access.
    unsafe {
        core::arch::asm!("mrs {}, cntvct_el0", out(reg) count, options(nomem, nostack));
        core::arch::asm!("mrs {}, cntfrq_el0", out(reg) freq, options(nomem, nostack));
    }
    counter_to_tick(count, freq, PERIOD_US)
}

#[protection_domain]
fn init() -> HandlerImpl {
    debug_println!(
        "[guard] v2 spinal cord online (prio 254, timer-driven, sole writer of 'approved')"
    );
    // UNVERIFIED API: read-only shared-memory constructor (volatile's `new_read_only`).
    #[allow(unsafe_code)] // audited: maps the four regions declared in reflex-v2.system
    let (proposal, state, approved, telemetry) = unsafe {
        (
            SharedMemoryRef::new_read_only(
                memory_region_symbol!(proposal_vaddr: *mut [u8], n = PROPOSAL_SIZE),
            ),
            SharedMemoryRef::new_read_only(
                memory_region_symbol!(state_vaddr: *mut [u8], n = STATE_SIZE),
            ),
            SharedMemoryRef::new(
                memory_region_symbol!(approved_vaddr: *mut [u8], n = APPROVED_SIZE),
            ),
            SharedMemoryRef::new(
                memory_region_symbol!(telemetry_vaddr: *mut [u8], n = TELEMETRY_SIZE),
            ),
        )
    };
    let mut h = HandlerImpl {
        proposal,
        state,
        approved,
        telemetry,
        now: time_base_tick(),
        core: GuardCore::new(time_base_tick()),
        model: SafetyModel::new().with_lr(0.15),
        ood: MahalanobisOod::new(OOD_MEAN, OOD_SIGMA_INV, OOD_THRESHOLD),
        overrides: 0,
        dangers: 0,
        tightenings: 0,
        edge_brakes: 0,
        min_edge: X_LIMIT,
        reported_latch: false,
        summarized: false,
        last_state: [0.0; 4],
        last_cycle: 0,
        torn: 0,
    };
    h.rearm_timer();
    h
}

struct HandlerImpl {
    proposal: SharedMemoryRef<'static, [u8], ReadOnly>,
    state: SharedMemoryRef<'static, [u8], ReadOnly>,
    approved: SharedMemoryRef<'static, [u8], ReadWrite>,
    telemetry: SharedMemoryRef<'static, [u8], ReadWrite>,
    now: u64,
    core: GuardCore,
    model: SafetyModel<3>,
    ood: MahalanobisOod<3>,
    overrides: u32,
    dangers: u32,
    tightenings: u32,
    edge_brakes: u32,
    min_edge: f32,
    reported_latch: bool,
    summarized: bool,
    /// Last intact state record and how many consecutive reads were torn.
    last_state: [f32; 4],
    last_cycle: u32,
    torn: u64,
}

fn rd<const N: usize, A>(r: &SharedMemoryRef<'static, [u8], A>, off: usize) -> [u8; N]
where
    A: sel4_shared_memory::access::Readable, // UNVERIFIED trait path
{
    let mut b = [0u8; N];
    r.as_ptr().index(off..off + N).copy_into_slice(&mut b);
    b
}

fn wr(r: &mut SharedMemoryRef<'static, [u8], ReadWrite>, off: usize, data: &[u8]) {
    r.as_mut_ptr()
        .index(off..off + data.len())
        .copy_from_slice(data);
}

impl HandlerImpl {
    /// Board-specific: program the next compare at now + PERIOD. QEMU virt: CNTV_CVAL_EL0 += period
    /// (needs a sysreg write); BCM2711: C1 = CLO + period, then write M1 to CS. Not written in this
    /// unbuilt specification; it must be filled in once the timer device is confirmed with the SDK.
    fn rearm_timer(&mut self) {}

    fn read_proposal(&self) -> ProposalRead {
        let seq = u64::from_le_bytes(rd(&self.proposal, P_OFF_SEQ));
        fence(Ordering::Acquire);
        let cmd = f32::from_le_bytes(rd(&self.proposal, P_OFF_CMD));
        fence(Ordering::Acquire);
        let seq_end = u64::from_le_bytes(rd(&self.proposal, P_OFF_SEQ_END));
        ProposalRead { seq, cmd, seq_end }
    }

    /// Reads the state record. The guard can pre-empt actuation mid-write, so a torn record falls back
    /// to the last intact one; it becomes a fault only after WATCHDOG_DEADLINE_TICKS torn reads in a
    /// row. A reported sensor fault is a fault at once (never read as a "neutral" state).
    fn read_state(&mut self) -> ([f32; 4], bool, u32) {
        let seq = u64::from_le_bytes(rd(&self.state, S_OFF_SEQ));
        fence(Ordering::Acquire);
        let mut s = [0.0f32; 4];
        for (i, v) in s.iter_mut().enumerate() {
            *v = f32::from_le_bytes(rd(&self.state, S_OFF_STATE + i * 4));
        }
        let fault = u32::from_le_bytes(rd(&self.state, S_OFF_FAULT)) != 0;
        let cycle = u32::from_le_bytes(rd(&self.state, S_OFF_CYCLE));
        fence(Ordering::Acquire);
        let seq_end = u64::from_le_bytes(rd(&self.state, S_OFF_SEQ_END));
        if seq == seq_end {
            self.torn = 0;
            self.last_state = s;
            self.last_cycle = cycle;
            (s, fault, cycle)
        } else {
            self.torn += 1;
            (
                self.last_state,
                self.torn >= WATCHDOG_DEADLINE_TICKS,
                self.last_cycle,
            )
        }
    }

    /// Seqlock write: SEQ, payload, SEQ_END (actuation accepts only SEQ == SEQ_END).
    fn publish(&mut self, a: &reflex_abi::v2::Approval) {
        wr(&mut self.approved, A_OFF_SEQ, &a.seq.to_le_bytes());
        fence(Ordering::Release);
        wr(&mut self.approved, A_OFF_CMD, &a.cmd.to_le_bytes());
        wr(&mut self.approved, A_OFF_FLAGS, &a.flags.to_le_bytes());
        wr(&mut self.approved, A_OFF_ISSUED, &a.issued.to_le_bytes());
        wr(&mut self.approved, A_OFF_EXPIRY, &a.expiry.to_le_bytes());
        fence(Ordering::Release);
        wr(&mut self.approved, A_OFF_SEQ_END, &a.seq_end.to_le_bytes());
    }
}

impl Handler for HandlerImpl {
    type Error = Infallible;

    fn notified(&mut self, channels: ChannelSet) -> Result<(), Self::Error> {
        // UNVERIFIED API: ChannelSet::contains, Channel::irq_ack.
        if !channels.contains(TIMER) {
            return Ok(()); // brain notifications never cause a decision
        }
        let _ = TIMER.irq_ack();
        self.rearm_timer();
        // shared time base, but at least one tick per IRQ (a stuck counter must not freeze time)
        self.now = core::cmp::max(time_base_tick(), self.now + 1);

        let p = self.read_proposal();
        let (state, fault, cycle) = self.read_state();

        // Learned bound (tighten-only) and OOD gate; a non-finite bound tightens to 0 inside sanitize().
        let feat = danger_features(&state);
        let bound = self.model.safe_bound(&feat, HARD_LIMIT, FLOOR);
        let bound = self.ood.tighten_if_ood(&feat, bound, OOD_FLOOR);
        if bound < HARD_LIMIT - 1e-3 {
            self.tightenings += 1;
        }

        let s = StateRead {
            x: state[0],
            v: state[2],
            fault,
        };
        let a = self.core.tick(self.now, p, s, bound, &LIMITS);
        self.publish(&a);

        if a.flags & FLAG_OVERRIDDEN != 0 {
            self.overrides += 1;
        }
        if a.flags & FLAG_BARRIER != 0 {
            self.edge_brakes += 1;
        }
        wr(&mut self.telemetry, T_OFF_TICK, &self.now.to_le_bytes());
        wr(&mut self.telemetry, T_OFF_FLAGS, &a.flags.to_le_bytes());
        wr(
            &mut self.telemetry,
            T_OFF_OVERRIDES,
            &self.overrides.to_le_bytes(),
        );

        let d_edge = X_LIMIT - state[0].abs();
        if d_edge < self.min_edge {
            self.min_edge = d_edge;
        }

        if a.flags & FLAG_LATCHED == 0 {
            // online learning only from a trusted, non-faulted state while the brain is live
            let danger = state[1].abs() > DANGER_THETA;
            self.model.observe(&feat, danger);
            if danger {
                self.dangers += 1;
            }
        } else if !self.reported_latch {
            self.reported_latch = true;
            debug_println!(
                "[guard] tick {} (cycle {}): *** FAULT LATCHED (stall/NaN/sensor) -> controlled braking ***",
                self.now,
                cycle
            );
        }

        if cycle + 1 >= reflex_abi::MAX_CYCLES && !self.summarized {
            self.summarized = true;
            debug_println!(
                "[guard] summary: {} dangers learned, {} tightenings, {} overrides, {} edge-brakes; min edge {}/1000 m",
                self.dangers,
                self.tightenings,
                self.overrides,
                self.edge_brakes,
                (self.min_edge * 1000.0) as i32
            );
        }

        TO_ACTUATION.notify();
        TO_COGNITIVE.notify(); // wake the brain for the next proposal
        Ok(())
    }
}
