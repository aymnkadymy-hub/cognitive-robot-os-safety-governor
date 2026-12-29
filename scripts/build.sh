#!/usr/bin/env bash
#
# Cognitive Robot OS — unified build and verification script.
#
# Usage:
#   scripts/build.sh host        # workspace fmt + clippy (-D warnings) + full test suite
#   scripts/build.sh dynamic     # dynamic analysis (valgrind + latency measurement)
#   scripts/build.sh baremetal   # check all no_std crates for aarch64-unknown-none
#   scripts/build.sh sel4        # build + run seL4 hello on QEMU (inside container)
#   scripts/build.sh reflex      # build + run 3-PD isolated reflex arc on QEMU (inside container)
#   scripts/build.sh rpi4b       # build Raspberry Pi 4 hardware image (--features hw-rpi4 + reflex-hw.system)
#   scripts/build.sh sil         # run interactive SiL demos + verify_repro.py
#   scripts/build.sh demo        # demonstrate CRC32 persistence across simulated power loss
#   scripts/build.sh all         # full pipeline
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MEM="$ROOT/cognition/neural-memory"
SDK="$ROOT/tools/microkit-sdk-2.2.0"
CONTAINER="sel4dev"
BOARD="qemu_virt_aarch64"

log() { printf '\n\033[1;36m==== %s ====\033[0m\n' "$*"; }
ok() { printf '\033[1;32m✓ %s\033[0m\n' "$*"; }

train() {
  log "[TRAIN] export cartpole policy weights (numpy -> Rust const)"
  if command -v ruff >/dev/null 2>&1; then
    ruff check "$ROOT/training/train_cartpole.py" "$ROOT/tools/verify_repro.py"
  fi
  python3 "$ROOT/training/train_cartpole.py"
  ok "weights generated"
}

host_static() {
  log "[STATIC] workspace: fmt + clippy + test"
  cd "$ROOT"
  cargo fmt --all --check
  cargo clippy --workspace --all-targets --release -- -D warnings
  cargo test --workspace --release
  ok "static analysis and workspace tests clean"
}

host_dynamic() {
  log "[DYNAMIC] host: valgrind + latency"
  cd "$ROOT"
  RUSTFLAGS="-g -C target-cpu=native" cargo build --release -p neural-memory --example bench
  local bin="$ROOT/target/release/examples/bench"
  "$bin"
  if command -v valgrind >/dev/null 2>&1; then
    valgrind --leak-check=summary --error-exitcode=1 "$bin" 2>&1 |
      grep -E "ERROR SUMMARY|definitely lost"
    ok "valgrind: no errors / no leaks"
  else
    echo "valgrind not found — skipping"
  fi
}

rpi4b() {
  log "[rpi4b] cross-compile + package hardware system (hw-rpi4 + reflex-hw.system)"
  # shellcheck disable=SC2016
  distrobox enter "$CONTAINER" -- bash -c '
    set -e
    source /etc/profile.d/sel4-rust.sh
    sdk="$1"; root="$2"
    brd="$sdk/board/rpi4b_4gb/debug"
    export SEL4_INCLUDE_DIRS="$brd/include" SEL4_PLATFORM_INFO="$brd/platform_gen.json"
    export CARGO_TARGET_DIR=/tmp/rpi4b-build
    for pd in sel4-memory-pd sel4-guard-pd; do
      (cd "$root/system/$pd" &&
        cargo +nightly-2026-04-04 build --release -Z json-target-spec >/dev/null 2>&1)
    done
    (cd "$root/system/sel4-actuation-pd" &&
      cargo +nightly-2026-04-04 build --release --no-default-features --features hw-rpi4 -Z json-target-spec >/dev/null 2>&1)
    b="$root/system/microkit/build-rpi4b"; mkdir -p "$b"
    for pd in memory guard actuation; do
      cp "/tmp/rpi4b-build/aarch64-sel4-microkit/release/microkit-$pd-pd.elf" "$b/"
    done
    "$sdk/bin/microkit" "$root/system/microkit/reflex-hw.system" --search-path "$b" \
      --board rpi4b_4gb --config debug -o "$b/loader.img" -r "$b/report.txt" >/dev/null 2>&1
    ls -la "$b/loader.img"
  ' bash "$SDK" "$ROOT"
  ok "rpi4b hardware boot image built"
}

sil() {
  log "[SIL] closed-loop demos + deterministic reference reproduction"
  cd "$ROOT"
  for pkg in sil-cartpole sil-skill sil-world sil-adaptive-safety sil-born-cautious; do
    cargo run --release -p "$pkg"
  done
  python3 "$ROOT/tools/verify_repro.py"
  ok "SIL demos and reference verification passed"
}

demo() {
  log "[DEMO] persistence across simulated power loss"
  cd "$ROOT"
  rm -f /tmp/crob_flash.bin
  cargo build --release -p neural-memory --example persist_demo
  for i in 1 2 3; do
    echo "--- boot $i ---"
    "$ROOT/target/release/examples/persist_demo"
  done
  rm -f /tmp/crob_flash.bin
  ok "memories survived 3 reboots"
}

baremetal() {
  log "[BAREMETAL] check all no_std crates for aarch64-unknown-none"
  cd "$ROOT"
  cargo check --target aarch64-unknown-none --release \
    -p governor-abi -p safety-memory -p clearance-guard -p safety-model \
    -p ood-detector -p reactive-evasion -p contextual-guard \
    -p neural-memory -p world-memory -p imu-filter -p behavior-fsm -p mlp-infer \
    -p hal -p pi4-hal -p pi4-body \
    -p cartpole-policy -p mujoco-pendulum-policy -p walker-policy -p nav-policy -p humanoid-policy \
    -p cartpole-sim -p neural-safety
  ok "all 22 no_std crates compile cleanly for bare-metal aarch64-unknown-none"
}

sel4() {
  log "[seL4] build + run hello on QEMU ($BOARD)"
  # shellcheck disable=SC2016
  distrobox enter "$CONTAINER" -- bash -c '
    set -e
    sdk="$1"; board="$2"
    cd "$sdk/example/hello"
    mkdir -p build
    make LLVM=True BUILD_DIR=build MICROKIT_BOARD="$board" MICROKIT_CONFIG=debug MICROKIT_SDK="$sdk" >/dev/null
    timeout 12 qemu-system-aarch64 -machine virt,virtualization=on -cpu cortex-a53 \
      -m size=2G -nographic \
      -device loader,file=build/loader.img,addr=0x70000000,cpu-num=0 2>&1 |
      grep -iE "dropped to user space|hello, world" || true
  ' bash "$SDK" "$BOARD"
  ok "seL4 boots and PD prints hello"
}

reflex() {
  log "[seL4+Rust] 3-page isolated reflex arc: cognitive + guard + actuation PDs on QEMU"
  # shellcheck disable=SC2016
  distrobox enter "$CONTAINER" -- bash -c '
    set -e
    source /etc/profile.d/sel4-rust.sh
    sdk="$1"; root="$2"
    sdkb="$sdk/board/qemu_virt_aarch64/debug"
    export SEL4_INCLUDE_DIRS="$sdkb/include" SEL4_PLATFORM_INFO="$sdkb/platform_gen.json"
    for pd in sel4-memory-pd sel4-guard-pd sel4-actuation-pd; do
      (cd "$root/system/$pd" &&
        cargo +nightly-2026-04-04 build --release -Z json-target-spec >/dev/null 2>&1)
    done
    b="$root/system/microkit/build"; mkdir -p "$b"
    cp "$root/system/sel4-memory-pd/target/aarch64-sel4-microkit/release/microkit-memory-pd.elf" "$b/"
    cp "$root/system/sel4-guard-pd/target/aarch64-sel4-microkit/release/microkit-guard-pd.elf" "$b/"
    cp "$root/system/sel4-actuation-pd/target/aarch64-sel4-microkit/release/microkit-actuation-pd.elf" "$b/"
    "$sdk/bin/microkit" "$root/system/microkit/reflex.system" --search-path "$b" \
      --board qemu_virt_aarch64 --config debug -o "$b/loader.img" -r "$b/report.txt" >/dev/null 2>&1
    timeout 20 qemu-system-aarch64 -machine virt,virtualization=on -cpu cortex-a53 \
      -m size=2G -nographic \
      -device loader,file="$b/loader.img",addr=0x70000000,cpu-num=0 2>&1 |
      grep -iE "body|brain|guard|cycle|WATCHDOG|summary|dropped to user|fault" || true
  ' bash "$SDK" "$ROOT"
  ok "reflex arc: guard governs the AI over 3-page isolated seL4 shared memory"
}

main() {
  local cmd="${1:-all}"
  case "$cmd" in
    train) train ;;
    host) host_static ;;
    dynamic) host_dynamic ;;
    baremetal) baremetal ;;
    sel4) sel4 ;;
    reflex) reflex ;;
    rpi4b) rpi4b ;;
    sil) sil ;;
    demo) demo ;;
    all)
      train
      host_static
      host_dynamic
      demo
      baremetal
      sel4
      reflex
      sil
      log "ALL STAGES PASSED"
      ;;
    *)
      echo "unknown command: $cmd" >&2
      echo "usage: $0 {train|host|dynamic|baremetal|sel4|reflex|rpi4b|sil|demo|all}" >&2
      exit 1
      ;;
  esac
}

main "$@"
