//! Guard PD (spinal cord) — highest-priority (`254`) deterministic safety protection domain on seL4.
//!
//! Enforces hardware capability isolation across three Microkit pages:
//! - `sensor_shm` (`ReadOnly`): physical state from `actuation-pd`.
//! - `proposal_shm` (`ReadOnly`): untrusted proposal + heartbeat from `cognitive-pd`.
//! - `approved_shm` (`ReadWrite`, sole writer): approved command read by `actuation-pd`.
//!
//! Delegates all governance math to the verified, host-tested `contextual_guard::ReflexGovernor`
//! (`SafetyMemory` + `SafetyModel` + `MahalanobisOod` + `ClearanceGuard` + Watchdog).

#![no_std]
#![no_main]

use clearance_guard::ClearanceGuard;
use contextual_guard::ReflexGovernor;
use governor_abi::{ApprovalFrame, ProposalFrame, SensorFrame, HARD_LIMIT, MAX_CYCLES, PAGE_SIZE};
use ood_detector::MahalanobisOod;
use sel4_microkit::{
    debug_println, memory_region_symbol, protection_domain, Channel, ChannelSet, Handler,
    Infallible,
};
use sel4_shared_memory::{
    access::{ReadOnly, ReadWrite},
    SharedMemoryRef,
};

const TO_ACTUATION: Channel = Channel::new(1);
const EDGE_DMIN: f32 = 0.5;
const OOD_THRESHOLD: f32 = 11.345;
const OOD_MEAN: [f32; 3] = [0.044_904_873, 0.007_411_593, 0.018_937_042];
const OOD_SIGMA_INV: [[f32; 3]; 3] = [
    [467.523_13, 0.0, 0.0],
    [0.0, 6693.6, 0.0],
    [0.0, 0.0, 9509.354],
];

#[protection_domain]
fn init() -> HandlerImpl {
    debug_println!(
        "[guard] spinal-cord online (prio 254, 3-page MMU isolation, SafetyMemory+SafetyModel+OOD+Clearance)"
    );
    let sensor_shm = unsafe {
        SharedMemoryRef::new_read_only(memory_region_symbol!(sensor_vaddr: *mut [u8], n = PAGE_SIZE))
    };
    let proposal_shm = unsafe {
        SharedMemoryRef::new_read_only(memory_region_symbol!(
            proposal_vaddr: *mut [u8],
            n = PAGE_SIZE
        ))
    };
    let approved_shm = unsafe {
        SharedMemoryRef::new(memory_region_symbol!(approved_vaddr: *mut [u8], n = PAGE_SIZE))
    };
    let ood = MahalanobisOod::new(OOD_MEAN, OOD_SIGMA_INV, OOD_THRESHOLD);
    let clearance = ClearanceGuard::new(EDGE_DMIN, 2.0, 2.5, 0.05);
    HandlerImpl {
        sensor_shm,
        proposal_shm,
        approved_shm,
        seq_approved: 0,
        gov: ReflexGovernor::new(ood, clearance),
    }
}

struct HandlerImpl {
    sensor_shm: SharedMemoryRef<'static, [u8], ReadOnly>,
    proposal_shm: SharedMemoryRef<'static, [u8], ReadOnly>,
    approved_shm: SharedMemoryRef<'static, [u8], ReadWrite>,
    seq_approved: u32,
    gov: ReflexGovernor<32>,
}

impl Handler for HandlerImpl {
    type Error = Infallible;

    fn notified(&mut self, _channels: ChannelSet) -> Result<(), Self::Error> {
        let sensor = SensorFrame::read_seqlock(|off, buf| {
            self.sensor_shm
                .as_ptr()
                .index(off..off + buf.len())
                .copy_into_slice(buf);
        });
        let proposal = ProposalFrame::read_seqlock(|off, buf| {
            self.proposal_shm
                .as_ptr()
                .index(off..off + buf.len())
                .copy_into_slice(buf);
        });

        let approval = match (sensor, proposal) {
            (Ok(sf), Ok(pf)) => self.gov.step(&sf, &pf),
            (Ok(sf), Err(_)) => ApprovalFrame::scalar(sf.cycle, 0.0, true, true, 0.0),
            (Err(_), _) => ApprovalFrame::scalar(0, 0.0, true, true, 0.0),
        };

        let approved_ptr = self.approved_shm.as_mut_ptr();
        let _ = approval.write_seqlock(&mut self.seq_approved, |off, data| {
            approved_ptr.index(off..off + data.len()).copy_from_slice(data);
        });

        if approval.emergency_stop {
            debug_println!(
                "[guard] cycle {}: *** WATCHDOG / TORN-IPC -> EMERGENCY STOP ***",
                approval.cycle
            );
        }

        if approval.cycle + 1 >= MAX_CYCLES {
            debug_println!(
                "[guard] summary: incidents={}, dangers={}, tightenings={}, edge_brakes={}, max_cap={}/1000",
                self.gov.memory.incident_count(),
                self.gov.dangers,
                self.gov.tightenings,
                self.gov.edge_brakes,
                (HARD_LIMIT * 1000.0) as i32
            );
        }

        TO_ACTUATION.notify();
        Ok(())
    }
}
