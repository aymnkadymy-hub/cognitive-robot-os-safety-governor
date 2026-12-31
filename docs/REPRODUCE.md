# Reproduction guide

The purpose of this guide is to help an independent reader compare selected host experiment
results with the committed reference outputs. Read the [recorded results](../results/README.md)
and [verification ledger](VERIFICATION.md) first, so the evidence being compared is clear.
Fixed seeds support repeatability. See [environment requirements](ENVIRONMENT.md) §2 for
toolchain and timing limits.

## 0. Host reproduction script

```bash
set -o pipefail
scripts/reproduce.sh | tee my-results.txt
```

This prints, in order:
- **(A)** host property tests that exercise sampled invariant cases;
- **(B)** paired evaluation: 6 environments × 8 methods × 40 seeds, with 95% CI;
- **(C)** the full 12-test reviewer battery;
- **(D)** the safety and progress ablation;
- **(E)** guard timing (host-dependent absolute numbers);
- **(F)** the stress experiment battery.

The script labels section B as five methods and section C as a ten-test battery in its output,
while the current reference files contain eight methods and 12 numbered experiments. The
reference tables contain the reported results; the script labels have not kept up with them.
The script does not run Kani, seL4/QEMU or physical hardware.

## 1. Paper tables, commands and reference files

| Paper artifact | Command (from repo root) | Reference output |
|---|---|---|
| Multi-environment evaluation + 95% CI | `(cd sim/sil-eval && cargo run --release)` | [`results/reference/B-sil-eval.txt`](../results/reference/B-sil-eval.txt) |
| 12-test reviewer battery (ablation, memory, adversarial, forgetting, transfer, stress, compute, failure, confirm_safe, scalability, FP/FN, long-horizon) | `(cd sim/sil-experiments && cargo run --release)` | [`results/reference/C-sil-experiments.txt`](../results/reference/C-sil-experiments.txt) |
| Pareto / mechanistic ablation | `(cd sim/sil-ablation && cargo run --release)` | [`results/reference/D-sil-ablation.txt`](../results/reference/D-sil-ablation.txt) |
| Guard-decision timing | `(cd sim/bench-guard && cargo run --release)` | [`results/reference/E-bench-guard.txt`](../results/reference/E-bench-guard.txt) |
| Stress / break battery | `(cd sim/sil-stress && cargo run --release)` | [`results/reference/F-sil-stress.txt`](../results/reference/F-sil-stress.txt) |
| Sampled tests related to Theorems 1–3 (envelope, tightening, verification-preservation) | `(cd components/safety-memory && cargo test --release)` | [`results/reference/A-proptest-safety-memory.txt`](../results/reference/A-proptest-safety-memory.txt) |
| Sampled tests related to Theorem 4 (clearance braking barrier) | `(cd components/clearance-guard && cargo test --release)` | [`results/reference/A-proptest-clearance-guard.txt`](../results/reference/A-proptest-clearance-guard.txt) |
| Learned-risk bound ≤ envelope | `(cd components/safety-model && cargo test --release)` | [`results/reference/A-proptest-safety-model.txt`](../results/reference/A-proptest-safety-model.txt) |

Additional SiL campaigns (supporting figures): `sim/sil-clearance` (67→0 hidden-hazard demo),
`sim/sil-ood` (OOD detection ROC/recall/precision), `sim/sil-generalize` (similarity-generalization
curve), `sim/sil-campaign` (E1–E12 evaluation campaign), `sim/sil-adversarial`
(multi-agent reciprocal-avoidance, cross-simulator unicycle dynamics, LearnedCBF baseline).

## 2. Checking the reference comparisons

The experiment binaries print human-readable tables prefixed by tags (`[eval]`, `[abl]`,
`[bench]`, etc.). The existing comparison below selects program-output lines from the reference evaluation and
the local result (ignoring Cargo compile messages on stderr):

```sh
(cd sim/sil-eval && cargo run --release 2>/dev/null) > /tmp/mine.txt
diff <(grep -E '^\[eval\]|^=== environment' /tmp/mine.txt) \
     <(grep -E '^\[eval\]|^=== environment' results/reference/B-sil-eval.txt) \
  && echo "EXACT MATCH"
```

A clean `EXACT MATCH` is evidence only if the observed run exited successfully, both files
are present and nonempty, and the intended records exist in both. It does not imply all
experiments, toolchains or platforms were reproduced. The separate
[reference text comparator](../tools/reference-output-compare/README.md) records input hashes,
selected scope and a supplied negative control. Missing or unreadable evidence is incomplete,
not a match. Hashes identify bytes, not the producer or actual execution. Timing in
`E-bench-guard.txt` depends on the host; both measurements and ratios can vary.

## 3. Optional: seL4-on-QEMU reflex arc

This is a build and boot recipe, not a recorded validation result for the current checkout.

Requires the optional container + Microkit SDK ([`ENVIRONMENT.md`](ENVIRONMENT.md) §3):

```sh
scripts/build.sh sel4     # build + boot seL4 "hello" on QEMU (sanity)
scripts/build.sh reflex   # build + boot Guard + Cognitive + Actuation PDs; the Guard preempts
                          # the (deliberately adversarial) brain on the verified microkernel
```
The stock `sel4` mode preserves each fresh build and raw serial log in
`kernel/build-stock-hello.*` (ignored by Git), even when a check fails.
The observer stops its own emulator as soon as both complete source-exact
boot and hello lines arrive in order, or after a three-second deadline.
A separate checker requires those lines and an intact receipt showing
intentional termination after the markers. Blank, missing, duplicated or
truncated lines, natural exit, timeout, interruption and forced kill are not
passes. An external hard kill may leave a partial log without a receipt.
The image and serial hashes are recorded for inspection. This checks stock
microkernel boot observations; it does not authenticate the SDK or establish
that the CROS application, its IPC or control behavior ran successfully.
The `reflex` recipe remains outside this stock check.

The paper reports a QEMU demonstration, and this recipe describes the expected behavior.
No matching boot trace is committed under `results/reference/`; a fresh run and preserved trace
are needed to independently validate the demonstration from this checkout.

## 4. Optional: full build and analysis pipeline

These are the existing build-script modes, not a statement that all modes have been run for the current revision.

```sh
scripts/build.sh host      # cargo test + clippy -D warnings + fmt --check, every crate
scripts/build.sh dynamic   # valgrind (no leaks) + latency bench
scripts/build.sh demo      # memories survive 3 simulated power-loss reboots
scripts/build.sh all       # everything in sequence
```

## 5. Timing scope

Historical runtime estimates were not independently measured for the current revision.
