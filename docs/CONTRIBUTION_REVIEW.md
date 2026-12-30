# Contribution review: JorgeGBeltre's architectural proposal

Status on 30 December 2026: **selective review in progress**. The purpose of this record is to
credit the originating proposals, retain independent evidence, and distinguish actual main-branch
changes from unmerged candidates. It is not a completion report or a safety certification.

## Proposal lineage

| PR | Pinned head | Disposition |
| --- | --- | --- |
| [#2](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/2) | `8e2208c6038b94ea863086c90fe605850a019115` | Closed, unmerged; historical contribution. |
| [#3](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/3) | `f1d2600877275a3ca0ad4a5c770c458ebfb36300` | Open, unmerged; broad proposal. |
| [#4](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/4) | `1b1702f4b19bb7536a3bc2d3f0499521e8f35e68` | Main-based selective draft; not merged. |
| [#5](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/5) | `7d6a7bb9248e53e8c57a576f6e4b708550bb094d` | Separate v2-based selective draft; not merged. |
| [#11](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/11) | `575bca5ad2913a71db3fc23e24c16f16b797b735` | Standalone reference comparison utility extracted and merged. |

The final trees for #2 and #3 are exactly identical
(`f42a849b444f1e17c893c491ccd95d69de1ac4fc`), despite different commit histories.
Their changed-path lists both contain 216 paths. The candidate lists contain 92 and 104 paths;
all 92 names occur in both candidates, but only 80 have identical present Git blobs and modes.
Twelve differ. Path/blob identity does not establish semantic equivalence or attribution;
some matching content predates the proposal.

## Contribution decisions

| Idea category | Current disposition and evidence |
| --- | --- |
| Evidence comparison tooling | Adopted on main through #11. A standalone text-only utility from the selective candidates, with synthetic fixtures, 14 unit tests and a dedicated CI job; it does not establish reproduction or physical validity. See [reference comparator](../tools/reference-output-compare/README.md). |
| Workspace dependency organization | Selective extraction of 60 existing dependency declarations into 11 workspace-level declarations, without a new workspace member, lockfile or feature change. Static normalization and manifest-only Cargo metadata checks are described below. No wholesale workspace redesign. |
| Shared generic arithmetic | Candidate implementation and documented sampled comparisons exist; implementation-wide equivalence and integration are not established on main. Held separately. |
| Compact artifact packaging | Data-level comparison and a slower standalone compile are reported in candidate notes. No adoption; broader benchmark evidence and compatibility remain unresolved. |
| Standalone abstract model evidence | Collection and fixed modular arithmetic models extracted from the selective candidate evidence with expanded negative controls. See [formal receipts](../verification/formal-math/RECEIPTS.md); this is not integration or proof of the runtime. |
| Documentation and evidence provenance | Selective credit and evidence boundaries recorded here and in #11; main's newer verification and simulator notes must not be overwritten by old candidate documentation. |
| Larger architecture, runtime, target and hardware proposals | Not adopted wholesale; no source-to-spec refinement, target execution or hardware validation has been established for the proposed architecture. Keep separate from the accepted evidence work. |

The independent changes in #6–#10 document or check ordinary mathematical models, host
lint, passive simulation observations and recording integrity. They must not be counted as
integration of the original architectural proposal or proof that a physical system is safe.

## Twelve different shared paths: branch-specific review

| Paths | Decision at this stage |
| --- | --- |
| `.github/workflows/ci.yml` | Keep the newer main workflow and its independent evidence jobs; do not replace it with either candidate's older workflow. |
| `Cargo.toml`, `Cargo.lock` | Keep branch-specific baselines. Static TOML comparison found 42 → 43 and 44 → 45 workspace members respectively, and 112 → 113 and 114 → 115 package entries. These counts are metadata, not a build or dependency-equivalence proof. |
| `components/contextual-guard/Cargo.toml`, `sim/sil-cartpole/Cargo.toml` | Distinct candidate dependency declarations; retain with their branch, not a cross-branch transplant. No execution in this review. |
| `README.md`, `docs/SELECTIVE_UPGRADE.md` | Preserve current main's newer evidence links; retain the two pinned candidate documents as historical, branch-specific receipts. |
| `sim/sil-coverage/src/main.rs` | Different source blobs; no implementation-equivalence claim or new integration in this review. |
| `verification/formal-math/prove_layout.py`, `LAYOUT-RESULTS.txt`, `LAYOUT-SOURCE-SHA256.txt`, `SHA256SUMS` (same directory) | Different source fingerprints and three differing manifest entries. Keep the receipts bound to their exact branch; do not transfer one as evidence for the other. No independent solver rerun of these candidate files in this review. |

The 12 additional paths in #5 include v2 documentation, branch-specific experiment and
manifest changes, and separate regression records. The reports are v2-only and are not
main-branch evidence.

## Independent dependency declaration check

The selective dependency extraction was motivated by [#3](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/3)
and its implementation in the review drafts. It centralizes 60 existing declarations in 35
member manifests using 11 root entries. The original relative paths and version requirements
resolve to the same declarations; no existing feature setting, package name, workspace member,
release profile or Cargo.lock byte is changed. The new dependency and feature proposals in
the drafts remain outside this extraction.

An independent TOML comparison checked the dependency keys, sections, resolved declaration
paths and version requirements against the exact main baseline. A separate manifest-only
fixture preserved all 42 member manifests and the original lockfile, with inert source
placeholders. Cargo 1.101.0 `metadata --no-deps --offline --locked` returned identical normalized
metadata for both fixture trees. The lockfile SHA-256 remained
`b28f0093dd624ed381cfd913df87334d251228bc6177d7c9b7af6be04b836463`.
This is manifest-level evidence, not execution or a source-level proof. The regular host
CI checks the actual repository separately.

## Where to review the original evidence

- [Main-based candidate receipt](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/blob/1b1702f4b19bb7536a3bc2d3f0499521e8f35e68/docs/SELECTIVE_UPGRADE.md):
  documents 130 passed tests, zero failures, one ignored, and four scoped non-LTO text
  comparisons. These are that candidate's recorded results, not fresh independent runs here.
- [V2-based candidate receipt](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/blob/7d6a7bb9248e53e8c57a576f6e4b708550bb094d/docs/SELECTIVE_UPGRADE.md):
  documents 218 passed tests, zero failures, one ignored, and quick-development E1/E6 CSV
  equality. This is not full V2 evaluation.
- Main [proposition ledger](../verification/formal-math/PROPOSITION_LEDGER.md) and
  [passive simulator evidence](../verification/simulator-evidence/README.md):
  independent evidence with stated limitations, separate from the draft receipts.

A checksum identifies a particular supplied artifact; it does not establish publisher
authenticity, source refinement or execution provenance. Keep historical outputs unchanged.

## Remaining review gate

For each distinct contribution, record the original revision, candidate relationship,
specific evidence, disposition and rationale. A large change is not a reason to dismiss an idea. Preserve the useful contribution at the
largest scope justified by the evidence. Conflicting or merely textually mergeable drafts
are not ready for a bulk merge. Any additional extraction must be understandable independently,
preserve evidence, and have appropriate checks on the exact proposed revision.
