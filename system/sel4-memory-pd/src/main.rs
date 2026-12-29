//! Cognitive/Brain PD — untrusted AI policy running at lower priority (`100`) on seL4.
//!
//! Hardware capability boundaries enforced by `reflex.system`:
//! - `sensor_shm` (`ReadOnly`): reads physical state published by `actuation-pd`.
//! - `proposal_shm` (`ReadWrite`): writes proposed command + liveness heartbeat.
//! - `approved_shm`: **UNMAPPED** (physically cannot forge or overwrite actuator commands).

#![no_std]
#![no_main]

use governor_abi::{ProposalFrame, SensorFrame, PAGE_SIZE};
use neural_memory::NeuralMemory;
use sel4_microkit::{
    debug_println, memory_region_symbol, protection_domain, Channel, ChannelSet, Handler,
    Infallible,
};
use sel4_shared_memory::{
    access::{ReadOnly, ReadWrite},
    SharedMemoryRef,
};

const TO_GUARD: Channel = Channel::new(1);
const STALL_CYCLE: u32 = 150;
const TARGET_X: f32 = 0.0;

#[protection_domain]
fn init() -> HandlerImpl {
    debug_println!("[brain] cognitive PD online (RO sensor_shm -> neural memory -> policy -> RW proposal_shm)");
    let sensor_shm = unsafe {
        SharedMemoryRef::new_read_only(memory_region_symbol!(sensor_vaddr: *mut [u8], n = PAGE_SIZE))
    };
    let proposal_shm = unsafe {
        SharedMemoryRef::new(memory_region_symbol!(
            proposal_vaddr: *mut [u8],
            n = PAGE_SIZE
        ))
    };
    HandlerImpl {
        sensor_shm,
        proposal_shm,
        seq_proposal: 0,
        memory: NeuralMemory::new(),
        heartbeat: 0,
    }
}

struct HandlerImpl {
    sensor_shm: SharedMemoryRef<'static, [u8], ReadOnly>,
    proposal_shm: SharedMemoryRef<'static, [u8], ReadWrite>,
    seq_proposal: u32,
    memory: NeuralMemory<64, 4>,
    heartbeat: u64,
}

impl Handler for HandlerImpl {
    type Error = Infallible;

    fn notified(&mut self, _channels: ChannelSet) -> Result<(), Self::Error> {
        let Ok(sensor) = SensorFrame::read_seqlock(|off, buf| {
            self.sensor_shm
                .as_ptr()
                .index(off..off + buf.len())
                .copy_into_slice(buf);
        }) else {
            return Ok(());
        };

        let bal = sensor.balance_state();
        let obs = bal.to_mujoco_obs(TARGET_X);
        self.memory.store(&obs, u64::from(sensor.cycle));
        let proposed = mujoco_pendulum_policy::command(&obs);

        if sensor.cycle == STALL_CYCLE {
            debug_println!(
                "[brain] cycle {}: (simulated STALL — heartbeat held)",
                sensor.cycle
            );
        } else {
            self.heartbeat += 1;
        }

        let proposal = ProposalFrame::scalar(self.heartbeat, proposed);
        let prop_ptr = self.proposal_shm.as_mut_ptr();
        let _ = proposal.write_seqlock(&mut self.seq_proposal, |off, data| {
            prop_ptr.index(off..off + data.len()).copy_from_slice(data);
        });
        TO_GUARD.notify();
        Ok(())
    }
}
