# Environment and setup

This guide records the reference Rust toolchain and the setup used for the documented host
experiments. It does not describe every detail of the original machine. The
[committed reference outputs](../results/README.md) and [reproduction guide](REPRODUCE.md)
explain the scope of those results.

The software-in-the-loop evaluation uses Rust and Cargo dependencies. An initial dependency
fetch may require network access, but these host experiments do not require a GPU or physical
robot. The seL4/QEMU recipe is optional. The current checkout does not include a reference
boot trace for the reported demonstration.

## 1. Host toolchain for the recorded Rust experiments

The reference setup lists the following versions. The [committed toolchain log](../results/reference/00-toolchain.txt)
records the Rust compiler; it does not separately record a Cargo version line:

```
rustc 1.96.0 (ac68faa20 2026-05-25)
cargo 1.96.0 (30a34c682 2026-05-25)
```

Install Rust via [rustup](https://rustup.rs). The recorded toolchain is the reference environment;
other versions are not established to reproduce every row bit-for-bit:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustc --version && cargo --version
```

Optional host analysis tools used by `scripts/build.sh` (not needed just to reproduce results):
`clippy`, `rustfmt` (rustup components), `valgrind`, `heaptrack`, `perf`, `shellcheck`.

## 2. Reproducibility design

- The experiment design uses a fixed-seed linear congruential generator (`Rng(seed)`) rather
  than wall-clock or operating-system randomness. The recorded outputs are not a proof that
  all program paths behave identically on every platform.
- The safety crates use bounded state and deterministic experiment seeds; these are design
  properties that support reproducibility, not a guarantee of identical results on every host.
- The evaluation uses seeds `1..=40`; **every (method × environment) cell sees the same worlds**
  (a *paired* comparison).
- Absolute timing and performance ratios can depend on the host (clock/cache/OS). The benchmark
  does not establish on-target worst-case execution time. Memory recall is bounded by capacity
  and scales with retained entries (see [experiment 10](EXPERIMENTS.md)).

## 3. Optional: seL4 / Microkit (QEMU) environment

The existing `scripts/build.sh sel4` and `reflex` recipes use this environment for the optional
seL4/QEMU demonstration. The seL4 toolchain is isolated from the host using a container. A
recipe is not evidence of a completed boot or implementation-level verification.

### 3a. The Microkit SDK is **not bundled** (it is ~600 MB and freely downloadable)
```sh
mkdir -p tools && cd tools
curl -sL -o microkit-sdk.tar.gz \
  https://github.com/seL4/microkit/releases/download/2.2.0/microkit-sdk-2.2.0-linux-x86-64.tar.gz
tar xzf microkit-sdk.tar.gz       # → tools/microkit-sdk-2.2.0/
```
Supports `qemu_virt_aarch64` (simulation) and `rpi4b_1gb/2gb/4gb/8gb` (future hardware).

### 3b. Isolated build container (Ubuntu 22.04 via distrobox/podman)
```sh
sudo pacman -S distrobox podman          # (or your distro's equivalent)
distrobox create --image docker.io/library/ubuntu:22.04 --name sel4dev --yes
distrobox enter sel4dev -- bash -c '
  sudo apt-get update
  sudo apt-get install -y build-essential curl clang lld qemu-system-arm pkg-config
  sudo mkdir -p /usr/local/{rustup,cargo} && sudo chown -R $USER /usr/local/{rustup,cargo}
  export RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo
  curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y \
     --no-modify-path --default-toolchain nightly --profile minimal
  export PATH=/usr/local/cargo/bin:$PATH
  rustup target add aarch64-unknown-none
  rustup component add rust-src
  echo "export RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:\$PATH" \
     | sudo tee /etc/profile.d/sel4-rust.sh
'
```

### 3c. Run seL4 "hello" on QEMU (sanity check)
```sh
distrobox enter sel4dev
cd tools/microkit-sdk-2.2.0/example/hello && mkdir -p build
make LLVM=True BUILD_DIR=build MICROKIT_BOARD=qemu_virt_aarch64 \
     MICROKIT_CONFIG=debug MICROKIT_SDK=$(pwd)/../..
qemu-system-aarch64 -machine virt,virtualization=on -cpu cortex-a53 -m size=2G \
  -nographic -device loader,file=build/loader.img,addr=0x70000000,cpu-num=0
# exit QEMU with Ctrl-A then X
```

## 4. Optional Python for policy training

The RL policies under [`training/`](../training/) are trained on the host (PyTorch/Stable-Baselines
style) and exported to ONNX, then stored in Rust `weights.rs` constants. Python training is
not needed to rerun the listed Rust reference experiments because the weights are already
committed. The separate [formal model checks](../verification/formal-math/README.md) and
[passive simulator evidence](../verification/simulator-evidence/README.md) have their own setup requirements.

## 5. Formal-verification tooling (optional)

Property tests run under plain `cargo test`. The `#[cfg(kani)]` proof harnesses require the
[Kani Rust verifier](https://model-checking.github.io/kani/). Property tests and Kani harnesses
provide different kinds of evidence. Current CI runs host tests, not Kani.
See [`VERIFICATION.md`](VERIFICATION.md).
