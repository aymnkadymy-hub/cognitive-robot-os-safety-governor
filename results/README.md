# Reference outputs — provenance

This directory contains recorded reference outputs used for reproduction comparisons. The
fixed-seed experiments support repeatability in the reference environment. These files are not
a universal safety ground truth; timing and cross-platform equality must be measured. See the
command mapping below for provenance.

## How these were produced
- Toolchain: `rustc 1.96.0` (recorded in [`reference/00-toolchain.txt`](reference/00-toolchain.txt)).
- Each file = `cargo run --release` (experiments) or `cargo test --release` (sampled host tests), stdout only.
- The current CI configuration compares selected or full outputs for B, C, D and F, with
  timing lines excluded for C. A clean comparison is meaningful only when the run completed,
  both files are present and nonempty, and the intended records exist in both. See the
  [standalone reference comparator](../tools/reference-output-compare/README.md) for explicit
  text scopes and negative controls. E is a host benchmark, not a CI reference gate.

## File → command provenance

| File | Produced by | Documented in |
|---|---|---|
| `reference/00-toolchain.txt` | `rustc --version` | — |
| `reference/A-proptest-safety-memory.txt` | `cd components/safety-memory && cargo test --release` | [`../docs/VERIFICATION.md`](../docs/VERIFICATION.md) |
| `reference/A-proptest-clearance-guard.txt` | `cd components/clearance-guard && cargo test --release` | VERIFICATION.md |
| `reference/A-proptest-safety-model.txt` | `cd components/safety-model && cargo test --release` | VERIFICATION.md |
| `reference/B-sil-eval.txt` | `cd sim/sil-eval && cargo run --release` | [`../docs/EVALUATION.md`](../docs/EVALUATION.md) |
| `reference/C-sil-experiments.txt` | `cd sim/sil-experiments && cargo run --release` | [`../docs/EXPERIMENTS.md`](../docs/EXPERIMENTS.md) |
| `reference/D-sil-ablation.txt` | `cd sim/sil-ablation && cargo run --release` | EXPERIMENTS.md §1, EVALUATION.md |
| `reference/E-bench-guard.txt` | `cd sim/bench-guard && cargo run --release` | EXPERIMENTS.md §7 |
| `reference/F-sil-stress.txt` | `cd sim/sil-stress && cargo run --release` | EXPERIMENTS.md §6, FORMAL_GUARANTEES.md §10 |

## Reading the recorded output

Reference C preserves the original program output, including legacy interpretations of the
poisoning and adversarial safe-signal experiments. The recorded numbers are unchanged;
the updated interpretation is in [Experiment 3](../docs/EXPERIMENTS.md#3-adversarial--toxicity--poisoning-the-memory)
and [Experiment 9](../docs/EXPERIMENTS.md#9-adversarial-confirm_safe--does-a-wrong-safe-signal-break-the-hard-guarantee).
These recorded increases in the unsafe-event metric should not be taken as evidence
of proven robustness or demonstrated recovery.

## Reproduce and compare
See [`../docs/REPRODUCE.md`](../docs/REPRODUCE.md). The quick check:
```sh
(cd sim/sil-eval && cargo run --release 2>/dev/null) > /tmp/mine.txt
diff <(grep -E '^\[eval\]|^=== environment' /tmp/mine.txt) \
     <(grep -E '^\[eval\]|^=== environment' results/reference/B-sil-eval.txt) \
  && echo "EXACT MATCH"
```
