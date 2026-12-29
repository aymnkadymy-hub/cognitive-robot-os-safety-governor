# Hardware Drivers & Raspberry Pi 4 Integration (`BCM2711`)

This document specifies the physical hardware abstraction (`hal`), the BCM2711 MMIO peripheral layer (`drivers/pi4-hal`), the MPU-6050 + TB6612 robot body implementation (`drivers/pi4-body`), and the seL4/Microkit hardware deployment (`system/microkit/reflex-hw.system`).

---

## 1. Dependency Inversion & Safety Boundary

- **`hal` (`#![no_std]`, `#![forbid(unsafe_code)]`):** Pure hardware-abstraction trait `RobotBody` (`sense_balance(&self) -> BalanceState`, `actuate(&mut self, command: f32)`) with **zero** dependencies on simulation physics.
- **`drivers/pi4-hal` (`#![no_std]`):** The **only** library crate permitted to perform `unsafe` volatile MMIO register reads/writes (`Mmio`), abstracted behind `trait Bus { fn read32(&self, off: usize) -> u32; fn write32(&self, off: usize, val: u32); }` so all bit-manipulation and polling timeouts are host-tested on mock buses.
- **`drivers/pi4-body` (`#![no_std]`, `#![forbid(unsafe_code)]`):** Generic `RealBody<B: Bus = Mmio>` fusing MPU-6050 accelerometer + gyroscope readings through `cognition/imu-filter` (`MahonyPitchFilter`) into `BalanceState::from_imu_pitch(pitch, pitch_rate)` and driving dual TB6612 H-bridge motor channels with fail-closed `0` PWM duty on non-finite commands.

---

## 2. BCM2711 MMIO Map & Pinout

Mapped exclusively into `actuation` (`cached="false"`, `perms="rw"`) in `system/microkit/reflex-hw.system`:

| Region | Physical Base (`BCM2711` Low-Peripheral) | Size | Microkit Symbol | Peripheral |
| :--- | :--- | :---: | :--- | :--- |
| `gpio` | `0xFE20_0000` | `0x1000` | `gpio_vaddr` | GPIO Function Select & Set/Clear |
| `pwm` | `0xFE20_C000` | `0x1000` | `pwm_vaddr` | PWM0 Mark-Space Channels 1 & 2 |
| `i2c` | `0xFE80_4000` | `0x1000` | `i2c_vaddr` | BSC1 Master I²C (~100 kHz, `DIV=1500`) |

### Wiring (`BCM` GPIO Numbering)
- **MPU-6050 IMU (`0x68` on BSC1):** `GPIO2` (`SDA`, `Alt0`), `GPIO3` (`SCL`, `Alt0`).
- **TB6612FNG Dual Motor Driver:**
  - Channel A: `GPIO5` (`AIN1`), `GPIO6` (`AIN2`), `GPIO12` (`PWMA`, `Alt0`).
  - Channel B: `GPIO20` (`BIN1`), `GPIO21` (`BIN2`), `GPIO13` (`PWMB`, `Alt0`).
  - Enable: `GPIO26` (`STBY`, driven high during `RealBody::init`).

---

## 3. Feature-Gated Selection in `system/sel4-actuation-pd`

`microkit-actuation-pd` selects its body implementation at compile time:
- **Default (`--features sim-twin`):** Links `sim/cartpole-sim` (`MujocoTwinBody`) for QEMU (`system/microkit/reflex.system`).
- **Hardware (`--no-default-features --features hw-rpi4`):** Links `drivers/pi4-hal` + `drivers/pi4-body` (`RealBody<Mmio>`) for physical Raspberry Pi 4 (`system/microkit/reflex-hw.system`), invoked by `scripts/build.sh rpi4b`.
