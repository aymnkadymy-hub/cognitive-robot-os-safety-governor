# Cognitive Robot OS: Adaptive Safety Governor

[![DOI](https://zenodo.org/badge/DOI/10.5281/zenodo.20645786.svg)](https://doi.org/10.5281/zenodo.20645786)
[![CI](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/actions/workflows/ci.yml/badge.svg)](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/actions/workflows/ci.yml)
[![License: AGPL-3.0-only](https://img.shields.io/badge/Code-AGPL--3.0--only-blue.svg)](LICENSE)

A learned robot policy can behave differently when it encounters conditions outside its training experience. The question behind this project is whether a separate safety governor can constrain proposed actions and adapt conservatively from previous incidents, while retaining fixed limits.

Cognitive Robot OS is the name of this research project. The repository contains an adaptive safety-governor prototype, not a complete operating system for robots. The design is intended for isolated protection domains on seL4/Microkit. The evidence available here is primarily host-based simulation, sampled tests and independent mathematical model checks.

[Research paper](https://doi.org/10.5281/zenodo.20645786) · [Repository map](docs/REPOSITORY_MAP.md) · [Evidence and limitations](#evidence-and-limitations) · [Independent simulator evidence](verification/simulator-evidence/README.md)

## How the research is organised

```text
Learned robot policy  -->  Safety governor  -->  Constrained output
                                  ^
                                  |
                         Fixed safety limits
                         and past observations
```

This diagram shows the intended responsibilities at a high level. It is not evidence that an isolated system has been verified or deployed on a physical robot. The experiments study the governor in simulated conditions, including changes to the environment and the availability of prior observations.

The approach could be relevant to industrial robot supervision, warehouse automation and other settings where learned behaviour needs independent safety oversight. These are possible applications, not tested deployments or industrial certifications.

## Where to start

| What to find | Start here |
|---|---|
| The research question and reported results | [Paper and DOI](https://doi.org/10.5281/zenodo.20645786), then [evaluation](docs/EVALUATION.md) |
| How the repository is structured | [Repository and crate map](docs/REPOSITORY_MAP.md) |
| Which claims have supporting evidence | [Verification ledger](docs/VERIFICATION.md) and [formal assumptions](docs/FORMAL_GUARANTEES.md) |
| How to inspect or reproduce the experiments | [Reference results](results/README.md), [experiment battery](docs/EXPERIMENTS.md) and [reproduction guide](docs/REPRODUCE.md) |
| What remains outside the current evidence | [Independent mathematical checks](verification/formal-math/README.md) and [passive simulator evidence](verification/simulator-evidence/README.md) |

## Evidence and limitations

The figures below are reported in the committed reference logs. They describe specific experiments and should not be read as general guarantees of safety or performance.

| Reference | Recorded result | What it establishes |
|---|---|---|
| Host tests | [14 safety-memory](results/reference/A-proptest-safety-memory.txt), [13 clearance-guard](results/reference/A-proptest-clearance-guard.txt) and [7 safety-model](results/reference/A-proptest-safety-model.txt) tests passed. | Sampled test evidence for these components, not a formal proof. |
| [Simulation evaluation](results/reference/B-sil-eval.txt) | Six simulated environments, eight methods and 40 paired seeds per cell, with 95% confidence intervals. | Comparisons of unsafe-event counts and distance in the repository's scenarios. |
| [Familiar-scenario ablation](results/reference/C-sil-experiments.txt) | Mean unsafe events rose from 0.0 to 29.0 when either memory or similarity was removed. | A scenario-specific sensitivity result. It does not establish the same behaviour elsewhere. |
| [Safety and progress comparison](results/reference/D-sil-ablation.txt) | The warm adaptive and conservative static configurations each recorded zero unsafe events; distance was 759 m and 420 m respectively. | A favourable comparison in this separate simulation run, not a physical safety guarantee. |
| [Timing benchmark](results/reference/E-bench-guard.txt) | Mean 38 ns on the reference x86-64 host for a fixed configuration. | A recorded host measurement, not on-target worst-case execution time. Memory recall cost changes with retained entries. |
| [Independent simulator evidence](verification/simulator-evidence/README.md) | Five passive synthetic fixtures, 15 same-host pairs with equal recorded state bytes, plus evidence-integrity checks. | Repeatability and recording evidence for those fixtures. This is separate from CROS execution and physical validation. |

### Where the results weaken

In the [evaluation](docs/EVALUATION.md), the cold adaptive method recorded fewer mean unsafe events than the repository's simulated CBF and Simplex implementations in all six environments. This does not establish superiority over every comparator or condition. Warm adaptation performed worse outside the familiar distribution, and another simulated learned baseline recorded fewer unsafe events in some noisy-sensor and sensor-dropout conditions. A separate [memory integrity experiment](results/reference/C-sil-experiments.txt) reported 0.2 unsafe events with unreliable memory versus 0.0 with clean memory. The [stress results](results/reference/F-sil-stress.txt) show further degradation under adverse conditions.

### Verification status

The repository contains sampled property tests, Kani bounded model-checking harnesses and mathematical proof sketches. The [verification ledger](docs/VERIFICATION.md), [formal assumptions and guarantees](docs/FORMAL_GUARANTEES.md) and [proposition ledger](verification/formal-math/PROPOSITION_LEDGER.md) describe the scope of each kind of evidence.

Current CI runs host tests, selected reference-output comparisons, independent abstract mathematical checks and a separate passive simulator job. It does not run Kani or seL4/QEMU, and does not establish source-to-specification refinement. The paper reports a seL4/QEMU demonstration; this checkout does not contain the corresponding reference boot trace. A separately executed classroom-only QEMU follow-up is summarised in [classroom virtual evidence](docs/CLASSROOM_VIRTUAL_EVIDENCE.md). It reports scoped software observations, not a new CI gate or independent validation of the safety governor. Physical-hardware validation and on-target timing remain outstanding.

## Reproduce the host results

For a first review, inspect the [recorded reference results](results/reference/) and their [provenance](results/README.md) before running anything. The [reproduction guide](docs/REPRODUCE.md) maps the reference artifacts to their experiments and commands. See the [environment requirements](docs/ENVIRONMENT.md) and [recorded toolchain](results/reference/00-toolchain.txt) (`rustc 1.96.0`). The documented host experiments do not require a GPU or robot hardware; an initial Cargo dependency fetch may need network access.

From the repository root, the existing host-test and reproduction procedure is:

```bash
set -o pipefail
cargo test --locked --release -p safety-memory -p clearance-guard -p safety-model
bash scripts/reproduce.sh | tee my-results.txt
```

The [CI workflow](.github/workflows/ci.yml) checks selected reference rows in B, C, D and F. Timing is excluded from the C comparison and the E benchmark is not a CI reference gate. A clean comparison is meaningful only if both files are nonempty, the run completed and the expected rows are present. For a file-only comparison and negative controls, use the [reference output comparator](tools/reference-output-compare/README.md).

## Repository layout

| Path | Purpose |
|---|---|
| [components/](components/) | Rust research components for safety governance and memory |
| [sim/](sim/) | Host software-in-the-loop experiments and benchmarks |
| [kernel/](kernel/), [drivers/](drivers/) | seL4 system descriptions and Raspberry Pi interface research |
| [training/](training/) | Optional research policy training and export |
| [scripts/](scripts/) | Build, reproduction and documentation utilities |
| [results/reference/](results/reference/) | Recorded reference results and logs |
| [verification/](verification/) | Independent mathematical models and passive simulator evidence |
| [docs/](docs/) | Design, evaluation, evidence and development notes |

The [contribution review](docs/CONTRIBUTION_REVIEW.md) documents earlier proposals, attribution, evidence and adoption decisions. It distinguishes work included in the current branch from separate research candidates.

## Repository milestones

The main-branch history records the initial research artifact and preprint DOI on 11 June 2026, followed by the shared [Cargo workspace](Cargo.toml) and [CI workflow](.github/workflows/ci.yml) on 12 June. These are repository milestones, not a complete timeline of the research.

## Citation and license

Companion research paper: *Verification-Preserving Adaptive Safety for Untrusted Robot Policies on a Formally Verified Microkernel*. Use [CITATION.cff](CITATION.cff) and the [preprint DOI](https://doi.org/10.5281/zenodo.20645786) when citing this work.

Current code is licensed under [AGPL-3.0-only](LICENSE). The accompanying paper, figures and prose documentation remain under CC BY 4.0. Previously released MIT-licensed copies retain their original rights. See the [license scope and attribution](NOTICE.md) and the [original MIT notice](LICENSES/MIT-legacy.txt).
