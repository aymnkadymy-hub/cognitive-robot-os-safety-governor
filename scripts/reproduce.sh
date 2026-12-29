#!/usr/bin/env bash
#
# Reproduce the safety-governance evaluation with a single command (deterministic; fixed seeds).
# Usage:  scripts/reproduce.sh   [> results.txt]
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

echo "================ REPRODUCIBILITY RUN ================"
echo "date(UTC-agnostic): deterministic outputs below"
echo "=== toolchain ==="
rustc --version || true
cargo --version || true

echo ""
echo "=== A) property tests = the theorems, machine-checked on many inputs ==="
for c in governor-abi safety-memory clearance-guard safety-model ood-detector contextual-guard; do
  printf '  %-18s ' "$c:"
  cargo test --release -p "$c" 2>&1 | grep "test result" | head -1
done

echo ""
echo "=== B) rigorous evaluation: 6 environments x 8 methods x 40 seeds, 95% CI ==="
cargo run --quiet --release -p sil-eval

echo ""
echo "=== C) full experiment battery (ablation/memory/adversarial/forgetting/transfer/stress/compute/failure) ==="
cargo run --quiet --release -p sil-experiments

echo ""
echo "=== D) Pareto ablation (safety-liveness frontier) ==="
cargo run --quiet --release -p sil-ablation | grep -E "abl\]"

echo ""
echo "=== E) guard timing (machine-dependent absolute numbers) ==="
cargo run --quiet --release -p bench-guard | grep -E "bench\]"

echo ""
echo "=== F) stress/break battery (noise, latency, physics shift, adversarial, perfect storm) ==="
cargo run --quiet --release -p sil-stress

echo ""
echo "================ END — experimental rows above are deterministic ================"
