//! Actuation/Body PD: the simulated robot body running on seL4.
//! Owns the cartpole physics, applies the **guard-approved command**, steps the physics, and publishes
//! the new state.
//!
//! **v2 specification, not built in this artifact** (no Microkit SDK / tools/rust-sel4 on the build
//! machine; rust-sel4 calls marked UNVERIFIED were written without the crate source at hand). It
//! targets `kernel/v2/reflex-v2.system`; the v1 behaviour is in git history.
//!
//! v2 changes (audit ids in brackets):
//! - Steps only when the **guard** notifies (channel 1); there is no channel to the brain any more and
//!   a notification on any other channel is ignored [brain-bypasses-guard-via-channel0].
//! - Maps `approved` read-only and is the sole writer of `state` (framed by a sequence number, with an
//!   explicit sensor-fault flag) [untrusted-pd-writes-approved-and-state, brain-controls-guard-inputs].
//! - Applies an approval only if `reflex_abi::v2::ActuationCore` finds it fresh (intact, newer sequence,
//!   not expired, finite, in the envelope); otherwise brakes the cart at a bounded deceleration
//!   [zero-is-not-safe-stop]. For the balancing pole this braking is not a stabilising fallback; a
//!   verified balance controller is still missing.
//! - The fall detector counts NaN as a fall [guard-nan-passthrough-kani-off-path].
//! - `now` is read from the shared hardware counter (`time_base_tick`, the same time base the guard
//!   stamps `issued`/`expiry` with), not counted from delivered guard notifications: seL4 coalesces
//!   signals, so a notification count fell behind the guard for good after two lost deliveries and
//!   then rejected every approval, and it never advanced without the guard, so expiry protected
//!   nothing (review; modelled as rows j/k of `sim/sil-protocol`).
//! - A non-finite velocity reading is handled inside `ActuationCore` (dead-reckoned estimate), so the
//!   fallback still brakes on a sensor fault instead of commanding 0.
//! - Residual: on QEMU virt this PD is woken only by the guard, so if the guard stops, nothing runs
//!   here and the actuator holds its last command (row g' of `sim/sil-protocol`).
//!   reflex-hw-v2.system declares an actuation timer IRQ (id 2) for that case, but this code does not
//!   handle it and the hardware actuation PD does not exist.

#![no_std]
#![no_main]
#![deny(unsafe_code)]

use cartpole_sim::mujoco_twin::FALL_ANGLE;
use core::sync::atomic::{fence, Ordering};
use hal::{MujocoTwinBody, RobotBody};
use reflex_abi::v2::{
    counter_to_tick, ActuationCore, Approval, Limits, APPROVED_SIZE, A_OFF_CMD, A_OFF_EXPIRY,
    A_OFF_FLAGS, A_OFF_ISSUED, A_OFF_SEQ, A_OFF_SEQ_END, FLAG_OVERRIDDEN, STATE_SIZE, S_OFF_CYCLE,
    S_OFF_FAULT, S_OFF_SEQ, S_OFF_SEQ_END, S_OFF_STATE,
};
use reflex_abi::MAX_CYCLES;
use sel4_microkit::{
    debug_println, memory_region_symbol, protection_domain, Channel, ChannelSet, Handler,
    Infallible,
};
use sel4_shared_memory::{
    access::{ReadOnly, ReadWrite},
    SharedMemoryRef,
};

/// Guard channel (id=1 in kernel/v2/reflex-v2.system): a new approval is ready.
const FROM_GUARD: Channel = Channel::new(1);
/// Guard timer period of this image (must equal the guard PD's PERIOD_US).
const PERIOD_US: u64 = 50_000;
/// Same limits as the guard (cart axis of the twin, 50 ms step).
const LIMITS: Limits = Limits {
    x_limit: 2.4,
    margin: 0.5,
    accel_per_unit: 2.0,
    a_brake: 1.5,
    dt: 0.05,
};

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
    debug_println!("[body] MuJoCo-twin physics PD online (v2: applies fresh guard approvals only)");
    // UNVERIFIED API: read-only shared-memory constructor (volatile's `new_read_only`).
    #[allow(unsafe_code)] // audited: maps the two regions declared in reflex-v2.system
    let (state, approved) = unsafe {
        (
            SharedMemoryRef::new(memory_region_symbol!(state_vaddr: *mut [u8], n = STATE_SIZE)),
            SharedMemoryRef::new_read_only(
                memory_region_symbol!(approved_vaddr: *mut [u8], n = APPROVED_SIZE),
            ),
        )
    };
    let mut h = HandlerImpl {
        state,
        approved,
        body: MujocoTwinBody::new(0.05),
        act: ActuationCore::new(),
        seq: 0,
        cycle: 0,
        max_theta: 0.05,
        fell: false,
        clamps: 0,
        fallbacks: 0,
    };
    // Publish the initial state; the guard's timer drives the loop from here.
    h.publish_state();
    debug_println!("[body] closed loop armed: {} cycles", MAX_CYCLES);
    h
}

struct HandlerImpl {
    state: SharedMemoryRef<'static, [u8], ReadWrite>,
    approved: SharedMemoryRef<'static, [u8], ReadOnly>,
    body: MujocoTwinBody, // digital twin of MuJoCo behind the HAL interface (replaced with real hardware later)
    act: ActuationCore,
    seq: u64,
    cycle: u32,
    max_theta: f32,
    fell: bool,
    clamps: u32,
    fallbacks: u32,
}

impl HandlerImpl {
    fn rd<const N: usize>(&self, off: usize) -> [u8; N] {
        let mut b = [0u8; N];
        self.approved
            .as_ptr()
            .index(off..off + N)
            .copy_into_slice(&mut b);
        b
    }
    fn write(&mut self, off: usize, data: &[u8]) {
        self.state
            .as_mut_ptr()
            .index(off..off + data.len())
            .copy_from_slice(data);
    }
    fn read_approval(&self) -> Approval {
        let seq = u64::from_le_bytes(self.rd(A_OFF_SEQ));
        fence(Ordering::Acquire);
        let a = Approval {
            seq,
            cmd: f32::from_le_bytes(self.rd(A_OFF_CMD)),
            flags: u32::from_le_bytes(self.rd(A_OFF_FLAGS)),
            issued: u64::from_le_bytes(self.rd(A_OFF_ISSUED)),
            expiry: u64::from_le_bytes(self.rd(A_OFF_EXPIRY)),
            seq_end: 0,
        };
        fence(Ordering::Acquire);
        Approval {
            seq_end: u64::from_le_bytes(self.rd(A_OFF_SEQ_END)),
            ..a
        }
    }
    /// Seqlock write of the state record: SEQ, payload, fault flag, cycle, SEQ_END.
    fn publish_state(&mut self) {
        let v = self.body.sense();
        let fault = v.iter().any(|f| !f.is_finite());
        self.seq += 1;
        self.write(S_OFF_SEQ, &self.seq.to_le_bytes());
        fence(Ordering::Release);
        let mut buf = [0u8; 16];
        for (i, f) in v.iter().enumerate() {
            buf[i * 4..i * 4 + 4].copy_from_slice(&f.to_le_bytes());
        }
        self.write(S_OFF_STATE, &buf);
        self.write(S_OFF_FAULT, &(fault as u32).to_le_bytes());
        self.write(S_OFF_CYCLE, &self.cycle.to_le_bytes());
        fence(Ordering::Release);
        self.write(S_OFF_SEQ_END, &self.seq.to_le_bytes());
    }
    /// ASCII rendering of the robot state (cart on track + pole tilt).
    fn render(&self, cycle: u32) {
        const W: usize = 31;
        let s = self.body.sense();
        let x = s[0];
        let theta = self.body.theta();
        let mut track = [b'.'; W];
        let norm = ((x + 2.4) / 4.8).clamp(0.0, 1.0);
        let col = (norm * (W as f32 - 1.0)) as usize;
        // Marker indicating pole tilt: \ left, | upright, / right.
        let marker = if theta > 0.06 {
            b'/'
        } else if theta < -0.06 {
            b'\\'
        } else {
            b'|'
        };
        track[col.min(W - 1)] = marker;
        let line = core::str::from_utf8(&track).unwrap_or("");
        debug_println!(
            "[view] cyc{:>3} [{}] x={}/1000 th={}/1000",
            cycle,
            line,
            (x * 1000.0) as i32,
            (theta * 1000.0) as i32
        );
    }

    fn summary(&self, cycles: u32) {
        debug_println!("[body] ===== closed-loop result =====");
        debug_println!(
            "[body] cycles={} balanced={} max|theta|={}/1000 (fall {}/1000) clamps={}",
            cycles,
            if self.fell { 0 } else { 1 },
            (self.max_theta * 1000.0) as i32,
            (FALL_ANGLE * 1000.0) as i32,
            self.clamps
        );
        if !self.fell {
            debug_println!(
                "[body] PASS: trained policy balanced the cartpole on seL4; guard kept it safe."
            );
        } else {
            debug_println!("[body] pole fell.");
        }
    }
}

impl Handler for HandlerImpl {
    type Error = Infallible;

    fn notified(&mut self, channels: ChannelSet) -> Result<(), Self::Error> {
        // UNVERIFIED API: ChannelSet::contains.
        if !channels.contains(FROM_GUARD) {
            return Ok(()); // only the guard may make the body act
        }
        if self.cycle >= MAX_CYCLES {
            return Ok(()); // loop has ended
        }
        let now = time_base_tick();
        let cycle = self.cycle;

        let rec = self.read_approval();
        if rec.flags & FLAG_OVERRIDDEN != 0 {
            self.clamps += 1;
        }
        let v = self.body.sense()[2]; // may be non-finite: ActuationCore dead-reckons
        let (cmd, fresh) = self.act.select(now, &rec, v, &LIMITS);
        if !fresh {
            self.fallbacks += 1;
        }

        // External disturbance (angular impulse) at specific cycles.
        if cycle == 100 || cycle == 200 {
            self.body.disturb(0.5);
            debug_println!("[body] cycle {}: external disturbance (+0.5 rad/s)", cycle);
        }

        // ★ Actuation via HAL: the body applies the checked command (will be PWM on real hardware).
        self.body.actuate(cmd);
        let theta = self.body.theta();
        let ath = if theta < 0.0 { -theta } else { theta };
        if ath > self.max_theta {
            self.max_theta = ath;
        }
        if !(ath <= FALL_ANGLE) {
            self.fell = true; // NaN counts as a fall
        }

        self.cycle = cycle + 1;
        self.publish_state();

        // Render the robot every 12 cycles (to visualize motion in the simulator).
        if cycle % 12 == 0 {
            self.render(cycle);
        }
        if self.cycle >= MAX_CYCLES {
            self.summary(self.cycle);
            debug_println!(
                "[body] actuation fallbacks (stale/invalid approvals): {}",
                self.fallbacks
            );
        }
        Ok(())
    }
}
