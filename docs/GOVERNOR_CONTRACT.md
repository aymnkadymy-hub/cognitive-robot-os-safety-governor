# Governor Contract — `cognitive-robot-os-safety-governor`

> **Status:** Normative (v1.0). Single source of truth for invariants, error handling, physical state types, shared-memory IPC frames, and persistence headers across all `no_std` crates and seL4 protection domains.

---

## 1. Cross-Cutting Rules (Mandatory Across All Core Crates)

1. **`no_std` & Zero Heap:** Every crate under `abi/`, `governor/`, `cognition/`, `hal/`, `drivers/`, and `policies/` compiles under `#![no_std]` (or `#![cfg_attr(not(test), no_std)]` where host `proptest` harnesses run) with **zero `alloc`** and bounded `O(1)` / `O(CAP)` loops.
2. **`unsafe` Confinement:** Every crate under `abi/`, `governor/`, `cognition/`, `hal/`, `policies/`, `sim/cartpole-sim`, and `drivers/pi4-body` declares `#![forbid(unsafe_code)]` (enforced in CI by `architecture_gates.rs`). Raw MMIO `read_volatile` / `write_volatile` is confined exclusively to `drivers/pi4-hal`, and Microkit region symbol binding is confined to `system/sel4-*-pd/src/main.rs`.
3. **Fail-Closed Numerical Boundaries:** Floating-point inputs entering any trust boundary (`SensorFrame`, `ProposalFrame`, `ClearanceGuard`, `MahalanobisOod`, `SafetyMemory`, `SafetyModel`, `ReactiveEvasion`, `RealBody`) are checked for finiteness (`is_finite()`). Any `NaN` or `±Inf` fails closed:
   - Commands clamp to `0.0` (motor stop) and set their `overridden` bit.
   - `ClearanceGuard::safe_speed` returns `0.0`.
   - `MahalanobisOod::is_ood` returns `true` (maximum tightening).
   - `SafetyMemory::effective_limit` returns `min(floor, static_limit)` and ignores corrupt updates.
   - `SafetyModel::risk` returns `1.0` (maximum danger) and ignores corrupt weight updates.
4. **Cross-Architecture Math Determinism:** Never call `std` floating-point transcendentals or fused multiply-add (`mul_add`) in production code; use `libm` (`sqrtf`, `expf`, `tanhf`, `sinf`, `cosf`, `atan2f`) identically in both `test` and `no_std` builds.

---

## 2. Canonical Types (`abi/governor-abi`)

### 2.1 Error Model
All fallible `no_std` operations return `GovResult<T> = Result<T, GovError>` (never `unwrap()` or slice-index `panic!` on external buffers):
- `InvalidParam`, `NonFiniteInput`, `BufferTooSmall`, `CorruptHeader`, `DimensionMismatch`, `CrcMismatch`, `TornRead`, `BusTimeout`, `BusError`.

### 2.2 Typed Physical State (`BalanceState`)
Replaces raw `[f32; 4]` arrays across `hal::RobotBody`, simulation twins, and hardware IMU drivers:

```rust
#[repr(C)]
pub struct BalanceState {
    pub x_m: f32,             // Linear position (m); 0.0 on IMU-only body
    pub theta_rad: f32,       // Pitch / tilt from vertical (rad)
    pub x_dot_mps: f32,       // Linear velocity (m/s); 0.0 on IMU-only body
    pub theta_dot_radps: f32, // Angular pitch rate (rad/s)
}
```

Constructors `BalanceState::from_cartpole`, `BalanceState::from_mujoco`, and `BalanceState::from_imu_pitch` convert each backend's native coordinates once at the boundary (`ub-mode` Boundary & Type System Discipline).

---

## 3. Three-Page seL4 / Microkit Shared-Memory Isolation

Enforced in `system/microkit/reflex.system` and `system/microkit/reflex-hw.system` and machine-checked by `governor/contextual-guard/tests/architecture_gates.rs`:

| Region (4 KB) | Frame Type | `actuation` (Prio 200) | `cognitive` (Prio 100, Untrusted) | `guard` (Prio 254, Verified) |
| :--- | :--- | :---: | :---: | :---: |
| `sensor_shm` | `SensorFrame` | **`rw` (sole writer)** | `r` | `r` |
| `proposal_shm` | `ProposalFrame` | **UNMAPPED** | **`rw` (sole writer)** | `r` |
| `approved_shm` | `ApprovalFrame` | `r` | **UNMAPPED** | **`rw` (sole writer)** |

Each frame begins with a 32-bit sequence counter (`seq` odd during write, even when quiescent) written/read via `write_seqlock` / `read_seqlock`. Any odd or mismatched sequence read by `guard-pd` or `actuation-pd` fails closed to `0.0` (safe stop).

---

## 4. Authenticated Persistence Formats (IEEE 802.3 CRC-32)

- **`SafetyMemory` (`SMEM` v1):** `magic = b"SMEM"` (4 B) + `version = 1u16` (2 B) + `dim: u16` (2 B) + `count: u32` (4 B) + `count × (DIM × 4 + 4)` incident records + trailing `crc32_ieee` (4 B). Verified in full before mutating destination memory.
- **`NeuralMemory::persist::AppendLog` (`NMEM`):** `MAGIC = 0x4E4D_454D` (4 B) + `seq: u64` (8 B) + `meta: u64` (8 B) + `embedding: [f32; DIM]` + trailing `crc32_ieee` (4 B) via shared `governor_abi::Crc32`.
