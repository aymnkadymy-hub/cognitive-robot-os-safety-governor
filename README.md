# Cognitive Robot OS: v2 research

[![Original preprint DOI](https://zenodo.org/badge/DOI/10.5281/zenodo.20645786.svg)](https://doi.org/10.5281/zenodo.20645786) · [CI workflow](.github/workflows/ci.yml) · [License](LICENSE)

A research prototype studying adaptive runtime safety for learned policies. This branch contains the later v2 evaluation and its host software model. It is not a release of a general-purpose robot operating system or evidence of physical robot validation.

## Start here

- [Research question and protocol](docs/v2/PROTOCOL.md) and [the October 28 addendum](docs/v2/PROTOCOL-ADDENDUM-2026-10-28.md): design, metrics, fixed parameters and disclosed development choices.
- [Stored v2 results](results/v2/) and [the recorded revision](results/v2/REVISION): historical experiment outputs. [E8 post-hoc results](results/v2-posthoc/) are separate.
- [Reader's guide](docs/v2/READER_GUIDE.md): version boundaries, source entry points and a development-only quick check.
- [Selective upgrade verification](docs/SELECTIVE_UPGRADE.md): the earlier reviewed candidate and the scope of its checks.
- [Formal evidence ledger](verification/formal-math/README.md): independent SMT obligations and their exact model boundaries, not a proof of the deployed system.
- [V2 regression observations](verification/v2-regression/README.md): version-specific development comparisons, including documented differences from earlier references; these do not establish scientific ground truth.

The v2 question concerns repeat incidents from onboard-detected hazards in unseen simulated layouts, task completion, and comparison with methods receiving the same incident stream. The protocol also studies calibration and limits of memory. This differs from the earlier June preprint evaluation; use the corresponding source and results when describing either study.

## Code and evidence

| Path | Purpose |
|---|---|
| [sim/sil-bench2/](sim/sil-bench2/) | v2 benchmark and experiment entry points |
| [sim/sil-protocol/](sim/sil-protocol/) | Host protocol model and software tests |
| [components/reflex-abi/src/v2.rs](components/reflex-abi/src/v2.rs) | v2 versioned data contracts; source code, not proof of target isolation |
| [components/](components/) | Rust libraries and software components |
| [results/v2/](results/v2/) | Recorded v2 E1–E7 and supplemental E1FP outputs, test logs and revision information |
| [results/v2-posthoc/](results/v2-posthoc/) | Separate E8 post-hoc analysis |
| [results/reference/](results/reference/) | Earlier V1 paper reference outputs; not v2 results |
| [docs/REPOSITORY_MAP.md](docs/REPOSITORY_MAP.md) | Core repository source map |

## Evidence boundaries

The protocol explicitly excludes a physical robot, a booted seL4 image, and independent third-party simulation. The seL4 configuration and host protocol are not substitutes for target execution or a completed formal proof. Preserve the paper's reported seed range and post-look choices separately from development runs. Property tests and generated proof harnesses are different kinds of evidence.

For a reader's quick check, use an isolated copy and a new output directory following the [reader's guide](docs/v2/READER_GUIDE.md). A clean development check is not a reproduction of the reported 30-seed protocol. Never overwrite the committed results to make a check pass.

## Authorship and citation

Author: **Ayman Kazem Yousef** (Undergraduate Student, Department of Artificial Intelligence Engineering, AlSafwa University). See [CITATION.cff](CITATION.cff) for the original preprint citation. The DOI identifies the earlier paper, not a publication or acceptance claim about the later v2 research.

Code is released under the **MIT** license; the paper, figures and prose documentation under **CC BY 4.0**. See [LICENSE](LICENSE).
