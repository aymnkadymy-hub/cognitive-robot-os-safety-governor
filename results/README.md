# Reference outputs: provenance and limits

This directory contains the recorded outputs used for reference comparisons. Start with the
file for the experiment or test you want to inspect. The [evaluation](../docs/EVALUATION.md)
explains the simulated comparisons, and the [verification ledger](../docs/VERIFICATION.md)
distinguishes tests from proof obligations.

The original logs remain unchanged. A fixed seed supports repeatability in the recorded setup,
but these files do not establish physical safety, cross-platform equality or the outcome of a
new run. Timing depends on the host.

## Recorded setup and comparison scope
- The [recorded toolchain](reference/00-toolchain.txt) identifies `rustc 1.96.0` and the reference setup's Rust package. Its historical wording about platform independence is not a cross-platform verification result.
- The experiment and sampled-test files record stdout from the `cargo run --release` and
  `cargo test --release` commands listed below. The files themselves are not proof of a current execution.
- The current CI configuration compares selected or full outputs for B, C, D and F, with
  timing lines excluded for C. A clean comparison is meaningful only when the run completed,
  both files are present and nonempty, and the intended records exist in both. See the
  [standalone reference comparator](../tools/reference-output-compare/README.md) for explicit
  text scopes and negative controls. E is a host benchmark, not a CI reference gate.

## Reference files and their recorded commands

| File | Produced by | Documented in |
|---|---|---|
| [`reference/00-toolchain.txt`](reference/00-toolchain.txt) | `rustc --version` | [Environment](../docs/ENVIRONMENT.md) |
| [`reference/A-proptest-safety-memory.txt`](reference/A-proptest-safety-memory.txt) | `cd components/safety-memory && cargo test --release` | [`../docs/VERIFICATION.md`](../docs/VERIFICATION.md) |
| [`reference/A-proptest-clearance-guard.txt`](reference/A-proptest-clearance-guard.txt) | `cd components/clearance-guard && cargo test --release` | [Verification](../docs/VERIFICATION.md) |
| [`reference/A-proptest-safety-model.txt`](reference/A-proptest-safety-model.txt) | `cd components/safety-model && cargo test --release` | [Verification](../docs/VERIFICATION.md) |
| [`reference/B-sil-eval.txt`](reference/B-sil-eval.txt) | `cd sim/sil-eval && cargo run --release` | [`../docs/EVALUATION.md`](../docs/EVALUATION.md) |
| [`reference/C-sil-experiments.txt`](reference/C-sil-experiments.txt) | `cd sim/sil-experiments && cargo run --release` | [`../docs/EXPERIMENTS.md`](../docs/EXPERIMENTS.md) |
| [`reference/D-sil-ablation.txt`](reference/D-sil-ablation.txt) | `cd sim/sil-ablation && cargo run --release` | [Experiments, §1](../docs/EXPERIMENTS.md), [Evaluation](../docs/EVALUATION.md) |
| [`reference/E-bench-guard.txt`](reference/E-bench-guard.txt) | `cd sim/bench-guard && cargo run --release` | [Experiments, §7](../docs/EXPERIMENTS.md) |
| [`reference/F-sil-stress.txt`](reference/F-sil-stress.txt) | `cd sim/sil-stress && cargo run --release` | [Experiments, §6](../docs/EXPERIMENTS.md), [Formal guarantees, §10](../docs/FORMAL_GUARANTEES.md) |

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
