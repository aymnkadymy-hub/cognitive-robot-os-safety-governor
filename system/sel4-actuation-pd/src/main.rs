//! Actuation/Body PD — drives either the MuJoCo digital twin (`--features sim-twin`, default)
//! or physical Raspberry Pi 4 BCM2711 hardware (`--no-default-features --features hw-rpi4`).
//!
//! Hardware capability boundaries enforced by `reflex.system` / `reflex-hw.system`:
//! - `sensor_shm` (`ReadWrite`, sole writer): publishes `BalanceState` to `cognitive` and `guard`.
//! - `approved_shm` (`ReadOnly`): reads only commands approved by `guard-pd`.
//! - `proposal_shm`: **UNMAPPED** (cannot accidentally consume unapproved brain commands).

#![no_std]
#![no_main]

#[cfg(all(feature = "sim-twin", feature = "hw-rpi4"))]
compile_error!("Enable either `sim-twin` or `hw-rpi4`, not both.");
#[cfg(not(any(feature = "sim-twin", feature = "hw-rpi4")))]
compile_error!("Enable one body backend feature: `sim-twin` or `hw-rpi4`.");

use governor_abi::{ApprovalFrame, BalanceState, SensorFrame, MAX_CYCLES, PAGE_SIZE};
use hal::RobotBody;
use sel4_microkit::{
    debug_println, memory_region_symbol, protection_domain, Channel, ChannelSet, Handler,
    Infallible,
};
use sel4_shared_memory::{
    access::{ReadOnly, ReadWrite},
    SharedMemoryRef,
};

#[cfg(feature = "sim-twin")]
use cartpole_sim::{mujoco_twin::FALL_ANGLE, MujocoTwinBody as ActiveBody};

#[cfg(feature = "hw-rpi4")]
use pi4_body::RealBody;
#[cfg(feature = "hw-rpi4")]
use pi4_hal::Mmio;
#[cfg(feature = "hw-rpi4")]
type ActiveBody = RealBody<Mmio>;
#[cfg(feature = "hw-rpi4")]
const FALL_ANGLE: f32 = 0.45;

const TO_COGNITIVE: Channel = Channel::new(0);
const X_LIMIT: f32 = 2.4;

#[cfg(feature = "sim-twin")]
fn build_body() -> ActiveBody {
    debug_println!("[body] MuJoCo-twin physics PD online (feature = sim-twin)");
    ActiveBody::new(0.05)
}

#[cfg(feature = "hw-rpi4")]
fn build_body() -> ActiveBody {
    debug_println!("[body] Raspberry Pi 4 BCM2711 hardware PD online (feature = hw-rpi4)");
    let gpio_base = memory_region_symbol!(gpio_vaddr: *mut [u8], n = PAGE_SIZE).as_ptr() as *mut u8 as usize;
    let pwm_base = memory_region_symbol!(pwm_vaddr: *mut [u8], n = PAGE_SIZE).as_ptr() as *mut u8 as usize;
    let i2c_base = memory_region_symbol!(i2c_vaddr: *mut [u8], n = PAGE_SIZE).as_ptr() as *mut u8 as usize;
    let body = unsafe {
        RealBody::new(
            Mmio::new(gpio_base),
            Mmio::new(pwm_base),
            Mmio::new(i2c_base),
        )
    };
    if body.init().is_ok() {
        body.calibrate_gyro(64);
    } else {
        debug_println!("[body] WARN: MPU-6050 I2C init failed; falling back to zeroed state");
    }
    body
}

#[protection_domain]
fn init() -> HandlerImpl {
    let sensor_shm = unsafe {
        SharedMemoryRef::new(memory_region_symbol!(sensor_vaddr: *mut [u8], n = PAGE_SIZE))
    };
    let approved_shm = unsafe {
        SharedMemoryRef::new_read_only(memory_region_symbol!(
            approved_vaddr: *mut [u8],
            n = PAGE_SIZE
        ))
    };
    let mut h = HandlerImpl {
        sensor_shm,
        approved_shm,
        seq_sensor: 0,
        cycle: 0,
        body: build_body(),
        max_theta: 0.0,
        fell: false,
        clamps: 0,
    };
    h.publish_state(0);
    debug_println!("[body] starting closed loop: {} cycles", MAX_CYCLES);
    TO_COGNITIVE.notify();
    h
}

struct HandlerImpl {
    sensor_shm: SharedMemoryRef<'static, [u8], ReadWrite>,
    approved_shm: SharedMemoryRef<'static, [u8], ReadOnly>,
    seq_sensor: u32,
    cycle: u32,
    body: ActiveBody,
    max_theta: f32,
    fell: bool,
    clamps: u32,
}

impl HandlerImpl {
    fn publish_state(&mut self, cycle: u32) -> BalanceState {
        let bal = self.body.sense_balance();
        let d_front = X_LIMIT - bal.x_m.abs();
        let frame = SensorFrame::from_balance(cycle, bal, d_front);
        let sensor_ptr = self.sensor_shm.as_mut_ptr();
        let _ = frame.write_seqlock(&mut self.seq_sensor, |off, data| {
            sensor_ptr.index(off..off + data.len()).copy_from_slice(data);
        });
        bal
    }
}

impl Handler for HandlerImpl {
    type Error = Infallible;

    fn notified(&mut self, _channels: ChannelSet) -> Result<(), Self::Error> {
        if self.cycle >= MAX_CYCLES {
            return Ok(());
        }

        let approval = ApprovalFrame::read_seqlock(|off, buf| {
            self.approved_shm
                .as_ptr()
                .index(off..off + buf.len())
                .copy_into_slice(buf);
        });

        let approved_cmd = match approval {
            Ok(af) => {
                if af.overridden_mask != 0 {
                    self.clamps += 1;
                }
                af.approved[0]
            }
            Err(_) => {
                self.clamps += 1;
                0.0
            }
        };

        #[cfg(feature = "sim-twin")]
        if self.cycle == 100 || self.cycle == 200 {
            self.body.disturb(0.5);
            debug_println!("[body] cycle {}: external disturbance (+0.5 rad/s)", self.cycle);
        }

        self.body.actuate(approved_cmd);
        let next = self.cycle + 1;
        let bal = self.publish_state(next);
        let ath = bal.theta_rad.abs();
        if ath > self.max_theta {
            self.max_theta = ath;
        }
        if ath > FALL_ANGLE {
            self.fell = true;
        }
        self.cycle = next;

        if next >= MAX_CYCLES {
            debug_println!(
                "[body] cycles={} balanced={} max|theta|={}/1000 clamps={}",
                next,
                u32::from(!self.fell),
                (self.max_theta * 1000.0) as i32,
                self.clamps
            );
        } else {
            TO_COGNITIVE.notify();
        }
        Ok(())
    }
}
