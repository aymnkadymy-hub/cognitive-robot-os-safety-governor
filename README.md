# Cognitive Robot OS — Adaptive Safety Governor

[![DOI](https://zenodo.org/badge/DOI/10.5281/zenodo.20645786.svg)](https://doi.org/10.5281/zenodo.20645786)
[![CI](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/actions/workflows/ci.yml/badge.svg)](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/actions/workflows/ci.yml)
[![License: AGPL-3.0-only](https://img.shields.io/badge/Code-AGPL--3.0--only-blue.svg)](LICENSE)

A research prototype for adaptive runtime safety between an untrusted learned robot policy
and its actuators, designed for isolated protection domains on seL4/Microkit. It studies
whether incident memory can adapt constraints within fixed limits. It is not a general-purpose
robot operating system.

[**Research paper**](https://doi.org/10.5281/zenodo.20645786) ·
[**Repository map**](docs/REPOSITORY_MAP.md) ·
[**Results and limitations**](#evidence-and-limitations) ·
[**Independent simulator evidence**](verification/simulator-evidence/README.md)

**Status:** host simulation reference results, sampled tests, and independent mathematical
model checks are available. Completed implementation-level proof runs and physical-hardware
validation are not established by this checkout.

## Evidence and limitations

| Evidence | Scope |
|---|---|
| Host test logs | Committed reference logs report [14 safety-memory](results/reference/A-proptest-safety-memory.txt), [13 clearance-guard](results/reference/A-proptest-clearance-guard.txt), and [7 safety-model](results/reference/A-proptest-safety-model.txt) tests passed, respectively. See the [verification ledger](docs/VERIFICATION.md). |
| [Simulation results](results/reference/B-sil-eval.txt) | Six environments, eight simulated methods, 40 paired seeds per cell; unsafe-event counts and distance, with 95% confidence intervals. |
| [Ablation](results/reference/C-sil-experiments.txt) and [safety–liveness comparison](results/reference/D-sil-ablation.txt) | In the familiar scenario, removing memory or similarity increases mean unsafe events from 0 to 29. In the separate ablation run, warm adaptation and the conservative static baseline each record zero unsafe events, with distances of 759 m and 420 m. These are scenario-specific results. |
| [Stress results](results/reference/F-sil-stress.txt) | The simulated collision metric degrades under adverse conditions. Containment of policy outputs within the static envelope is not a guarantee of collision-free physical operation. |
| [Independent simulator evidence](verification/simulator-evidence/README.md) | Five passive synthetic fixtures, recording alignment and evidence-integrity checks; separate from CROS execution or physical validation. |
| [Timing results](results/reference/E-bench-guard.txt) | The reference x86-64 host mean is 38 ns for a fixed configuration. Memory recall scales with the retained entries (see experiment 10 in [C](results/reference/C-sil-experiments.txt)); this is not an on-target worst-case execution-time measurement. |

The [evaluation](docs/EVALUATION.md) reports lower mean unsafe-event counts for the cold adaptive
method than the repository's reactive CBF and Simplex implementations in all six simulated
environments; it does not establish superiority over every comparator or condition. In particular,
the warm method's results degrade out of distribution, and another simulated learned baseline
has a lower unsafe-event count in some noisy and dropout conditions. The poisoning experiment also
reports 0.2 unsafe events versus 0.0 for clean memory, despite more conservative motion.
These results describe the simulated experimental metric, not a general safety guarantee.

**Verification status:** property tests exercise sampled inputs; they are not formal proofs.
The repository includes Kani bounded model-checking harnesses and mathematical proof sketches
([assumptions and guarantees](docs/FORMAL_GUARANTEES.md), [ledger](docs/VERIFICATION.md)).
The current workflow runs host tests, selected reproduction comparisons, and separate
[independent mathematical model checks](verification/formal-math/README.md), plus a distinct
[passive simulator job](verification/simulator-evidence/README.md). It does not
run Kani or seL4/QEMU or establish source-to-spec refinement. Read the
[proposition ledger](verification/formal-math/PROPOSITION_LEDGER.md) for each claim's scope.
The paper reports a seL4/QEMU demonstration; this checkout contains an optional build/boot recipe
but does not include a corresponding reference boot trace. Physical-hardware validation and
on-target timing are outstanding.

## Reproduce the host results

Use the recorded Rust toolchain from [the reference log](results/reference/00-toolchain.txt)
(`rustc 1.96.0`) where possible. Cargo dependencies may require network access for the initial
fetch; the host experiments do not need a GPU or robot hardware.

From the repository root:

```bash
set -o pipefail
cargo test --locked --release -p safety-memory -p clearance-guard -p safety-model
bash scripts/reproduce.sh | tee my-results.txt
```

To rerun and compare the evaluation rows used by CI:

```bash
cargo run --locked --release -p sil-eval > my-B.txt
diff <(grep -E '^\[eval\]|^=== environment' my-B.txt) \
     <(grep -E '^\[eval\]|^=== environment' results/reference/B-sil-eval.txt)
```

A clean diff is meaningful only if the run completed, both files are nonempty and the
intended rows exist in both. It does not confirm every experiment or platform. For a separate
file-only check with explicit scope and a negative control, see the
[reference comparator](tools/reference-output-compare/README.md). The [CI workflow](.github/workflows/ci.yml) runs workspace format, check, lint and test
steps and compares the B, C, D and F outputs (timing is not compared for C; the E benchmark is
not a CI reference gate). Absolute timing depends on the host. See the full
[reproduction guide](docs/REPRODUCE.md) and [environment requirements](docs/ENVIRONMENT.md).

## Repository layout

| Path | Purpose |
|---|---|
| [components/](components/) | Rust safety-memory and guard-related crates; seL4 protection domains build separately |
| [sim/](sim/) | Host software-in-the-loop experiments and benchmarks |
| [kernel/](kernel/), [drivers/](drivers/) | seL4 system descriptions and Raspberry Pi interfaces |
| [training/](training/) | Optional policy training and export |
| [scripts/](scripts/) | Reproduction, build and documentation utilities |
| [results/reference/](results/reference/) | Recorded reference outputs, with [provenance and commands](results/README.md) |
| [Reference output comparator](tools/reference-output-compare/README.md) | Standalone text comparison with explicit normalization and negative controls |
| [Contribution review](docs/CONTRIBUTION_REVIEW.md) | Proposal attribution, branch-specific evidence, and adoption status |
| [verification/](verification/) | Independent arithmetic models and passive simulator evidence |
| [docs/](docs/) | Design, assumptions, verification and experiment notes |

Read the [repository and crate map](docs/REPOSITORY_MAP.md) first, followed by
the [experimental evaluation](docs/EVALUATION.md), [experiment battery](docs/EXPERIMENTS.md),
[verification ledger](docs/VERIFICATION.md), and [formal assumptions and proof sketches](docs/FORMAL_GUARANTEES.md).

## Repository milestones

The main-branch history records the initial research artifact and preprint DOI on
11 June 2026, followed by the shared [Cargo workspace](Cargo.toml) and
[CI workflow](.github/workflows/ci.yml) on 12 June. These are repository milestones,
not a timeline of the entire research project.

## Citation and license

Companion research paper: *Verification-Preserving Adaptive Safety for Untrusted Robot Policies
on a Formally Verified Microkernel*. Use [CITATION.cff](CITATION.cff) and the
[preprint DOI](https://doi.org/10.5281/zenodo.20645786) when citing this work.

Current code is licensed under [AGPL-3.0-only](LICENSE). The accompanying paper, figures and
prose documentation remain under CC BY 4.0. Previously released MIT-licensed copies retain
their original rights; see [license scope and attribution](NOTICE.md) and the
[original MIT notice](LICENSES/MIT-legacy.txt).
