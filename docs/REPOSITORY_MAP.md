# Repository map: concepts and paths

Use this map to find the source or evidence associated with a research concept. The group
names below are descriptive and are not additional directories. The existing paths and
relative Cargo dependencies are unchanged.

For a research or industry review, start with the [README](../README.md) for the scope,
the [evaluation](EVALUATION.md) for the recorded comparisons, and the
[verification ledger](VERIFICATION.md) for the limits of the evidence. Then use this map
to locate the relevant component. The [reproduction guide](REPRODUCE.md) explains which
reference comparisons can be repeated. No physical deployment or certification is established
by the presence of a component in this map.

All host crates are members of a single **Cargo workspace** (root [`Cargo.toml`](../Cargo.toml):
one lockfile, one shared `target/`, the release profile defined once). See
[Workspace layout](#workspace-layout) below.

## Conceptual grouping

### Safety guard components (`governor/`)
| Crate | Role |
|---|---|
| [`components/safety-memory/`](../components/safety-memory/) | **Claim A core.** Adaptive, tighten-only safety envelope: incident memory + similarity retrieval + effective-limit `Λ(c) = min(L0, …) ≤ L0`; optional evidence-based bounded relaxation (`confirm_safe`). |
| [`components/clearance-guard/`](../components/clearance-guard/) | Clearance braking barrier `v_safe(d)` (Theorem 4) for **sensed** hazards. |
| [`components/safety-model/`](../components/safety-model/) | Learned per-context risk bound (logistic), clamped to the static envelope. |
| [`components/contextual-guard/`](../components/contextual-guard/) | Context-based effective-limit selection and arbitration. |
| [`components/ood-detector/`](../components/ood-detector/) | Mahalanobis out-of-distribution gate (caution on novel contexts). |
| [`components/reactive-evasion/`](../components/reactive-evasion/) | Supporting constraint component; see the evidence ledger for its test and proof-harness status. |
| [`components/neural-safety/`](../components/neural-safety/) | Supporting safety integration code. |

### Neural-semantic memory (`memory/`)
| Crate | Role |
|---|---|
| [`components/memory/`](../components/memory/) | Neural-semantic memory: meaning-vector store, similarity recall, persistence across power loss (`persist.rs`), memory tiers (`tiers.rs`). |
| [`components/world-memory/`](../components/world-memory/) | World-level memory abstraction. |

`components/safety-memory/` also fits in this group because it provides memory for safety governance.

### Tests and proof harnesses (`verification/`)
Tests and proof harnesses live inside the crates (Rust `#[test]`, `proptest`, and
`#[kani::proof]`). The [verification ledger](VERIFICATION.md) maps these to claims and
explains the available evidence and limitations. Seven crates contain Kani proof harnesses:
`safety-memory`, `clearance-guard`, `ood-detector`, `imu-filter`, `reactive-evasion`,
`reflex-abi` and `brain-os-abi`. Their presence is not evidence of completed proof runs.

### Software-in-the-loop experiments (`experiments/`)
The experiments are under [`sim/`](../sim/). Each crate is a standalone binary that prints a result table.
The [reproduction guide](REPRODUCE.md) maps the experiments to paper tables.

The Python files under `sim/` are **optional host-side tooling, not part of any reported
result**: Gymnasium/MuJoCo environments used for training (`car_env.py`, `minecraft_env.py` +
`minecraft_steve.xml`/`minecraft_world.xml`/`car_arena.xml`, a blocky-humanoid walking
testbed), live viewers (`watch_mujoco.py`, `watch_steve_live.py`, `car_rl_watch.py`,
`view_cartpole.py`, `view_coverage.py`), and the corresponding trainers (`train_steve.py`,
`car_drive.py`). No Python is needed to reproduce the paper's numbers
([`ENVIRONMENT.md`](ENVIRONMENT.md) §4).

### seL4 and Microkit system (`os/`)
| Path | Role |
|---|---|
| [`components/sel4-guard-pd/`](../components/sel4-guard-pd/) | Guard protection domain, described as highest priority in the intended system. |
| [`components/sel4-memory-pd/`](../components/sel4-memory-pd/) | Cognitive and memory protection domain. |
| [`components/sel4-actuation-pd/`](../components/sel4-actuation-pd/) | Actuation protection domain (reads `OFF_APPROVED` only). |
| [`components/reflex-abi/`](../components/reflex-abi/), [`components/brain-os-abi/`](../components/brain-os-abi/) | Shared-memory ABIs between PDs. |
| [`kernel/reflex.system`](../kernel/reflex.system), [`kernel/reflex-hw.system`](../kernel/reflex-hw.system) | Microkit system descriptions (QEMU and hardware). |
| [`components/hal/`](../components/hal/), [`drivers/`](../drivers/) | HAL + Raspberry Pi 4 drivers (I2C/UART/GPIO, IMU, camera). |

### Learned policies and perception (`policies/`)
`components/policy`, `nav-policy`, `cartpole-policy`, `humanoid-policy`, `walker-policy`,
`mujoco-pendulum-policy`, `perception`, `behavior-fsm`, `cartpole-sim`, `imu-filter`.
Trained host-side under [`training/`](../training/) (PPO/SAC → ONNX → Rust `weights.rs`).

### `scripts/`, `results/`, `docs/`
[`scripts/reproduce.sh`](../scripts/reproduce.sh) (one-command repro),
[`scripts/build.sh`](../scripts/build.sh) (full build, static and dynamic analysis),
[`results/reference/`](../results/reference/) (committed reference outputs),
and this `docs/` tree.

## Workspace layout
The root [`Cargo.toml`](../Cargo.toml) defines a workspace over all host crates: **one
`Cargo.lock`** (a single source of truth for dependency versions), one shared `target/`
directory for build caching, and the release profile declared in one place.
The workspace and per-crate invocation styles are documented below:

```sh
cargo test --release -p safety-memory          # from the workspace root
(cd components/safety-memory && cargo test --release)   # per-crate, as reproduce.sh does
```

The `no_std` safety crates remain isolated from the `std` experiment harnesses at the *crate*
level (separate compilation units, `#![forbid(unsafe_code)]`, `cfg_attr(not(test), no_std)`);
the workspace only unifies dependency resolution and build caching.

**Excluded from the workspace:** the three seL4 protection domains
(`components/sel4-guard-pd`, `sel4-memory-pd`, `sel4-actuation-pd`). They build against a
custom `aarch64-sel4-microkit` target with `-Z build-std` and depend on `tools/rust-sel4`
(set up per [`ENVIRONMENT.md`](ENVIRONMENT.md) §3), so each keeps its own `Cargo.lock` and is
built from its own directory.
