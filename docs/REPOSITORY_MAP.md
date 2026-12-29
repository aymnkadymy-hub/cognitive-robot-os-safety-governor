# Repository Map — Domain Architecture & Crate Index

The repository is organized by **explicit architectural responsibility** using a single Cargo workspace ([`Cargo.toml`](../Cargo.toml)) with centralized `[workspace.dependencies]`. Every crate retains its stable package name (`cargo test -p safety-memory`, `cargo run --release -p sil-eval`, etc.) while enforcing clean inward dependency rules.

## Domain Directory Layout

### `abi/` — Canonical Contract & Zero-Trust Wire Framing
| Crate | Role |
|---|---|
| [`abi/governor-abi/`](../abi/governor-abi/) | Normative contract ([`GOVERNOR_CONTRACT.md`](GOVERNOR_CONTRACT.md)): `GovError`/`GovResult`, typed `BalanceState`, fail-closed scalar/vector command clamping, IEEE CRC-32, and seqlock-synchronized 3-page frames (`SensorFrame`, `ProposalFrame`, `ApprovalFrame`). |

### `governor/` — Verified Safety Governor (`#![no_std]`, `#![forbid(unsafe_code)]`)
| Crate | Role |
|---|---|
| [`governor/safety-memory/`](../governor/safety-memory/) | **Claim A core.** Adaptive tighten-only incident envelope `Λ(c) ≤ L0`, optional bounded relaxation (`confirm_safe`), and CRC-32 authenticated `SMEM` v1 persistence. |
| [`governor/clearance-guard/`](../governor/clearance-guard/) | Kinematic braking barrier `v_safe(d)` (Theorem 4) for sensed hazards, fail-closed on `NaN`. |
| [`governor/safety-model/`](../governor/safety-model/) | Online egocentric logistic danger model clamped to `[floor, L0]`. |
| [`governor/ood-detector/`](../governor/ood-detector/) | Mahalanobis out-of-distribution safety gate ([`OOD_INTEGRATION.md`](OOD_INTEGRATION.md)). |
| [`governor/reactive-evasion/`](../governor/reactive-evasion/) | Worst-case velocity-obstacle safe-approach cap for fast moving hazards. |
| [`governor/contextual-guard/`](../governor/contextual-guard/) | Multi-modal `ContextualGuardian` + host-tested seL4 `ReflexGovernor` compositor + architectural XML/RAM/`unsafe` test gates. |

### `cognition/` — Memory, Filtering, Decision & Shared Inference (`#![no_std]`, `#![forbid(unsafe_code)]`)
| Crate | Role |
|---|---|
| [`cognition/neural-memory/`](../cognition/neural-memory/) | Fixed-capacity vector store (`libm::sqrtf` L2 normalization), 3-tier recall (`tiers.rs`), and CRC-32 power-loss journal (`persist.rs`). |
| [`cognition/world-memory/`](../cognition/world-memory/) | Queryable spatial-semantic world map (embedding + pose + class + timestamp). |
| [`cognition/imu-filter/`](../cognition/imu-filter/) | Deterministic Mahony complementary pitch filter with online gyro-bias estimation. |
| [`cognition/behavior-fsm/`](../cognition/behavior-fsm/) | Mission finite-state machine (`Idle`/`Search`/`Approach`/`Act`/`Recover`) with safety preemption. |
| [`cognition/mlp-infer/`](../cognition/mlp-infer/) | Shared allocation-free dense layer & activation primitives (`linear`, `linear_le_bytes`, `relu`, `tanh_act`, `clamp_unit`). |

### `hal/` & `drivers/` — Pure Hardware Abstraction & BCM2711 Peripherals
| Crate | Role |
|---|---|
| [`hal/`](../hal/) | Pure `RobotBody` trait over `BalanceState` (zero simulation dependencies). |
| [`drivers/pi4-hal/`](../drivers/pi4-hal/) | BCM2711 GPIO, PWM, and BSC1 I²C register drivers (`Bus` trait + sole `unsafe` MMIO layer). |
| [`drivers/pi4-body/`](../drivers/pi4-body/) | `RealBody<B: Bus>` (MPU-6050 + TB6612) implementing `hal::RobotBody` ([`HARDWARE_DRIVERS.md`](HARDWARE_DRIVERS.md)). |

### `policies/` — Untrusted Learned Brains (`#![no_std]`, `#![forbid(unsafe_code)]`)
`policies/cartpole-policy`, `policies/mujoco-pendulum-policy`, `policies/walker-policy`, `policies/nav-policy`, and `policies/humanoid-policy` (binary `weights.bin` via `include_bytes!`). All delegate inference math to `cognition/mlp-infer` and are trained offline under [`training/`](../training/).

### `system/` — seL4 / Microkit Protection Domains & Capability XMLs
| Path | Role |
|---|---|
| [`system/microkit/reflex.system`](../system/microkit/reflex.system) | 3-page single-writer Microkit system (`sensor_shm`, `proposal_shm`, `approved_shm`) for QEMU. |
| [`system/microkit/reflex-hw.system`](../system/microkit/reflex-hw.system) | Hardware Microkit system mapping BCM2711 MMIO exclusively into `actuation`. |
| [`system/sel4-guard-pd/`](../system/sel4-guard-pd/) | Priority-254 Guard PD executing `contextual_guard::ReflexGovernor`. |
| [`system/sel4-memory-pd/`](../system/sel4-memory-pd/) | Priority-100 untrusted Cognitive PD (`approved_shm` unmapped). |
| [`system/sel4-actuation-pd/`](../system/sel4-actuation-pd/) | Priority-200 Actuation PD (`--features sim-twin` default, `--features hw-rpi4` for Pi 4). |

### `sim/` & `tools/` — Software-in-the-Loop Campaigns & Tooling
- [`sim/sim-core/`](../sim/sim-core/): Single canonical 64-bit deterministic LCG PRNG shared across all SiL campaigns.
- [`sim/cartpole-sim/`](../sim/cartpole-sim/): CartPole and MuJoCo-twin physics implementing `hal::RobotBody`.
- [`sim/baselines/neural-safety/`](../sim/baselines/neural-safety/): Matched-compute learned-safety baselines (*Neural CBF / Shielded RL / Neural Simplex*) evaluated by `sil-eval`.
- `sim/sil-*` & `sim/bench-guard`: Standalone deterministic evaluation binaries ([`REPRODUCE.md`](REPRODUCE.md)).
- [`tools/verify_repro.py`](../tools/verify_repro.py): Cross-platform deterministic diff verifier against `results/reference/`.
- [`tools/host-sim/`](../tools/host-sim/): Optional Python Gymnasium/MuJoCo/OpenCV viewers and XML arenas.
