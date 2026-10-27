//! Cognitive/Brain PD (Phase D0) — the brain running on seL4.
//! Each cycle: reads the body state, stores it in neural memory (perception + memory), runs
//! the trained neural policy → proposed command, and publishes it as a framed proposal record.
//!
//! **v2 specification, not built in this artifact** (no Microkit SDK / tools/rust-sel4 on the build
//! machine; rust-sel4 calls marked UNVERIFIED were written without the crate source at hand). It
//! targets `kernel/v2/reflex-v2.system`; the v1 behaviour is in git history.
//!
//! v2 changes (audit ids in brackets):
//! - Maps `proposal` read-write and `state`/`telemetry` **read-only** (setvars `proposal_vaddr`,
//!   `state_vaddr`, `telemetry_vaddr`); it has no mapping of `approved` and no channel to actuation
//!   [untrusted-pd-writes-approved-and-state, brain-bypasses-guard-via-channel0].
//! - Publishes the proposal as `P_OFF_SEQ`, command, `P_OFF_SEQ_END` with release fences; the guard's
//!   watchdog counts a strictly increasing, intact sequence as progress (the v1 heartbeat word is gone)
//!   [watchdog-has-no-time-source].
//! - Reads the state record only if intact (`S_OFF_SEQ == S_OFF_SEQ_END`) and not flagged as a sensor
//!   fault; otherwise it proposes nothing this cycle (the guard brakes after its deadline).
//! - Woken by the guard (channel 1) once per guard tick; it no longer notifies the guard, whose
//!   decisions are timer driven.

#![no_std]
#![no_main]

use core::sync::atomic::{fence, Ordering};
use neural_memory::NeuralMemory;
use reflex_abi::v2::{
    PROPOSAL_SIZE, P_OFF_CMD, P_OFF_SEQ, P_OFF_SEQ_END, STATE_SIZE, S_OFF_CYCLE, S_OFF_FAULT,
    S_OFF_SEQ, S_OFF_SEQ_END, S_OFF_STATE, TELEMETRY_SIZE,
};
use sel4_microkit::{
    debug_println, memory_region_symbol, protection_domain, Channel, ChannelSet, Handler,
    Infallible,
};
use sel4_shared_memory::{
    access::{ReadOnly, ReadWrite},
    SharedMemoryRef,
};

/// Guard channel (id=1 in kernel/v2/reflex-v2.system): the guard's per-tick wake-up.
const FROM_GUARD: Channel = Channel::new(1);
/// Single cycle in which the brain "stalls": it publishes nothing (one missed proposal is within the
/// guard's watchdog deadline, so this demonstrates jitter tolerance, not a trip).
const STALL_CYCLE: u32 = 150;
/// Task: balance the cart at this target position (0.0 = center).
/// Change it (e.g. to 0.6) to give the robot a different task: "move right and balance there".
const TARGET_X: f32 = 0.0;

#[protection_domain]
fn init() -> HandlerImpl {
    debug_println!("[brain] cognitive PD online (state-perception -> memory -> trained policy)");
    // UNVERIFIED API: read-only shared-memory constructor (volatile's `new_read_only`).
    // The telemetry region (guard feedback) is mapped read-only; it is not read yet, but the symbol
    // must exist because both v2 system files patch `telemetry_vaddr` into this image.
    let (proposal, state, telemetry) = unsafe {
        (
            SharedMemoryRef::new(
                memory_region_symbol!(proposal_vaddr: *mut [u8], n = PROPOSAL_SIZE),
            ),
            SharedMemoryRef::new_read_only(
                memory_region_symbol!(state_vaddr: *mut [u8], n = STATE_SIZE),
            ),
            SharedMemoryRef::new_read_only(
                memory_region_symbol!(telemetry_vaddr: *mut [u8], n = TELEMETRY_SIZE),
            ),
        )
    };
    HandlerImpl {
        proposal,
        state,
        _telemetry: telemetry,
        memory: NeuralMemory::new(),
        seq: 0,
    }
}

struct HandlerImpl {
    proposal: SharedMemoryRef<'static, [u8], ReadWrite>,
    state: SharedMemoryRef<'static, [u8], ReadOnly>,
    /// Guard feedback (mode, overrides); read-only, kept mapped for a future feedback path.
    _telemetry: SharedMemoryRef<'static, [u8], ReadOnly>,
    memory: NeuralMemory<64, 4>,
    seq: u64,
}

impl HandlerImpl {
    fn read(&self, off: usize, buf: &mut [u8]) {
        self.state
            .as_ptr()
            .index(off..off + buf.len())
            .copy_into_slice(buf);
    }
    fn write(&mut self, off: usize, data: &[u8]) {
        self.proposal
            .as_mut_ptr()
            .index(off..off + data.len())
            .copy_from_slice(data);
    }
    fn read_u64(&self, off: usize) -> u64 {
        let mut b = [0u8; 8];
        self.read(off, &mut b);
        u64::from_le_bytes(b)
    }
    fn read_u32(&self, off: usize) -> u32 {
        let mut b = [0u8; 4];
        self.read(off, &mut b);
        u32::from_le_bytes(b)
    }
    /// Seqlock read of the state record: `None` if torn (actuation was mid-write) or sensor-faulted.
    fn read_state(&self) -> Option<([f32; 4], u32)> {
        let seq = self.read_u64(S_OFF_SEQ);
        fence(Ordering::Acquire);
        let mut buf = [0u8; 16];
        self.read(S_OFF_STATE, &mut buf);
        let fault = self.read_u32(S_OFF_FAULT) != 0;
        let cycle = self.read_u32(S_OFF_CYCLE);
        fence(Ordering::Acquire);
        if seq != self.read_u64(S_OFF_SEQ_END) || fault {
            return None;
        }
        let mut s = [0.0f32; 4];
        for (i, v) in s.iter_mut().enumerate() {
            let mut b = [0u8; 4];
            b.copy_from_slice(&buf[i * 4..i * 4 + 4]);
            *v = f32::from_le_bytes(b);
        }
        Some((s, cycle))
    }
    /// Framed proposal: SEQ, command, SEQ_END (the guard accepts only SEQ == SEQ_END, strictly newer).
    fn publish(&mut self, cmd: f32) {
        self.seq += 1;
        self.write(P_OFF_SEQ, &self.seq.to_le_bytes());
        fence(Ordering::Release);
        self.write(P_OFF_CMD, &cmd.to_le_bytes());
        fence(Ordering::Release);
        self.write(P_OFF_SEQ_END, &self.seq.to_le_bytes());
    }
}

impl Handler for HandlerImpl {
    type Error = Infallible;

    fn notified(&mut self, channels: ChannelSet) -> Result<(), Self::Error> {
        // UNVERIFIED API: ChannelSet::contains.
        if !channels.contains(FROM_GUARD) {
            return Ok(());
        }
        let Some((state, cycle)) = self.read_state() else {
            return Ok(()); // torn or faulted state: propose nothing
        };

        // Perception + memory: store the state as an embedding (experience).
        self.memory.store(&state, cycle as u64);

        // The body is a MuJoCo twin and publishes state in MuJoCo order [x, θ, ẋ, θ̇]; apply position target to x.
        let obs = [state[0] - TARGET_X, state[1], state[2], state[3]];
        // Trained MuJoCo policy → normalized command (the body converts it to force via gear).
        let proposed = mujoco_pendulum_policy::command(&obs);

        // One skipped proposal simulates a stall (within the watchdog deadline: no trip).
        if cycle == STALL_CYCLE {
            debug_println!(
                "[brain] cycle {}: (simulated STALL — no proposal published)",
                cycle
            );
        } else {
            self.publish(proposed);
        }
        Ok(())
    }
}
