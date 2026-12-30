# Contribution review: JorgeGBeltre's architectural proposal

Status on 30 December 2026: **category-level contribution inventory complete; implementation and target review remain held**. The purpose of this record is to
credit the originating proposals, retain independent evidence, and distinguish actual main-branch
changes from unmerged candidates. It records the completed category-level review, not a completed implementation audit or a safety certification.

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
| Shared generic arithmetic | The identical helper-library manifests and docs in #4/#5 describe a promising reuse strategy and candidate-only synthetic parity. The standalone module has no independent main caller; adding it alone would be unused. Keep this as an evaluated candidate until its actual integration and evidence can be established. Main has separate, merged abstract arithmetic checks. |
| Compact artifact packaging | An important observed size reduction: the complete proposal tree has about 65.3% fewer raw blob bytes than its historical base. Candidate notes report data-level comparison and slower standalone compilation. This motivates continued evaluation, but size alone does not establish packaging equivalence or performance. |
| Standalone abstract model evidence | Collection and fixed modular arithmetic models extracted from the selective candidate evidence with expanded negative controls. See [formal receipts](../verification/formal-math/RECEIPTS.md); this is not integration or proof of the runtime. |
| Documentation and evidence provenance | Selective credit and evidence boundaries recorded here and in #11; main's newer verification and simulator notes must not be overwritten by old candidate documentation. |
| Larger architecture, runtime, target and hardware proposals | Not adopted wholesale; no source-to-spec refinement, target execution or hardware validation has been established for the proposed architecture. Keep separate from the accepted evidence work. |

The independent changes in #6–#10 document or check ordinary mathematical models, host
lint, passive simulation observations and recording integrity. They must not be counted as
integration of the original architectural proposal or proof that a physical system is safe.

## Original architecture tree accounting

The original historical base `2e5b1558376accf377a8be45206a22418f87c83f` contains 166
non-tree entries; the final #3 tree contains 164. Comparing the union of raw path names and
Git blob identities yields 231 changed paths. GitHub's 216-file PR count uses its own rename
and change representation, so the two counts are not contradictory.

| Raw tree relationship | Paths |
| --- | ---: |
| Same path, different content or mode | 55 |
| New path with new content | 55 |
| New path reusing exact old content | 32 |
| Old path whose exact content survives elsewhere | 33 |
| Old path whose exact content is absent in the proposal | 56 |

These counts describe exact blob identity and location, not functionality, authorship or errors.
A removed textual representation may be replaced intentionally by a new binary representation.
A matching blob at another path identifies a possible relocation or duplicate, not proof of a
one-to-one rename. The proposal's raw tree blob bytes fell from 5,098,294 to 1,770,475, a
65.27% reduction. This is substantial and merits credit as a storage-size benefit of the
overall proposed tree. It is not compressed Git repository size, RAM, build speed, runtime
speed or proof of information-preserving conversion. The size calculation reads public Git
tree metadata only, not the binary data or executable source.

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

## Category-level disposition index

The following index covers the distinct categories in the summary of the original
proposal (#2/#3). It is a decision record at category level, not a claim that all
216 changed files have been independently verified line by line. #2 is the earlier
submission and #3 retains the same final tree. Credit the original proposal once,
without attributing pre-existing or later independent work to its author.

| Original proposal category | Disposition on main | Evidence and unresolved question |
| --- | --- | --- |
| Domain-tier reorganization and boundary enforcement | Not adopted as a bulk change | #15 accounts for the original tree and relocations. No independent equivalence of the new layout is established. |
| Centralized workspace dependencies | Adopted in a smaller scope (#13) | 60 existing declarations consolidated into 11 entries without changing lockfile, features or member set. Manifest-level checks establish this limited equivalence, not a universal build-equivalence theorem. |
| Unified interfaces, data typing and coordinate conventions | Retained as candidate | A useful design objective. The changed interfaces and associated behavior are not established equivalent by current evidence. |
| Numerical edge-case handling | Not integrated wholesale | Independent abstract arithmetic checks do not verify the proposed runtime numerical behavior. |
| Persistence and layout claims | Retained as candidate | Current integer encoding and abstract collection checks cover precisely the ledger's mathematical domains, not the complete implementation or layout contract. |
| Shared arithmetic helpers, math consistency and duplication | Partially addressed | #6/#8/#14 add independent mathematical evidence; #7 is an independent narrow lint correction. No runtime adoption of the candidate helper library or universal math equivalence is claimed. |
| HAL layering and hardware-driver changes | Retained as candidate | No established implementation/target or physical validation for these proposals in the current review. |
| Compact generated artifact representation | Benefit measured; representation not adopted | #15 records a 65.27% decrease in raw tree blob bytes. No information-preserving conversion, runtime improvement, or build-speed claim established by that measurement. |
| Removal of unused stubs and historical paths | Not adopted wholesale | Exact tree identities and path relationships are accounted for in #15. A relocation or deletion alone does not establish that an entry is dispensable. |
| System/target architecture and isolation | Retained as separate research candidate | Historical candidate receipts and the original contribution are preserved; no implementation or physical-safety conclusion follows from host evidence. |
| Simulator/benchmark reorganization | Partially addressed, independently | #11 adopts the standalone reference-text comparison utility. #9/#10 independently add passive simulator and recording-integrity evidence. Neither adopts the proposed simulator architecture nor proves robot behavior. |
| Documentation, repository structure and reproducibility evidence | Partially adopted | #12/#15 credit lineage and observed storage size; #11/#13/#14 document their own scopes. Candidate archive documents remain pinned separately from main. |
| CI and target-verification proposals | Retained selectively | Main's current independent host, formal-model, passive-simulator and reference-text checks are preserved. A candidate's historical checks are not proof for a different revision or physical system. |

For traceability, the GitHub changed-file list for pinned #3 contains the following
top-level groups (counts describe API-reported paths, not distinct semantic changes):

| Group | Count |
| --- | ---: |
| Root and .github | 5 |
| ABI, cognition, components | 64 |
| Docs | 6 |
| Drivers, governor, HAL, hardware, kernel | 25 |
| Policies | 18 |
| Scripts, sim, system, tools, training | 98 |
| Total | 216 |

Every original summary category is represented above. This closes the *category
inventory*, not the implementation or source-proof review. The still-open candidates
retain separate baselines and are not ready for a wholesale merge.

### Current main evidence, separately attributed

The current [proposition ledger](../verification/formal-math/PROPOSITION_LEDGER.md)
contains 16 identified mathematical/definition-consistency obligations:
five encoding, four chunk-index, two evidence-label, four abstract collection and
one modular projection. These are the exact modeled obligations, not 16 proofs of
the software implementation. The ledger also distinguishes counterexamples,
sensitivity controls and unverified source correspondence.

The merged review sequence [#6](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/6)
through [#16](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/16)
was checked on GitHub. The independently developed evidence work is credited
separately from #11's extracted comparator and #13's selective dependency
organization. The historical #4 and #5 test receipts remain branch-specific;
they do not establish the behavior of current main or each other.

This record documents why each proposal category is accepted, partially addressed
or held for further evidence. It is not a closure of #3, #4 or #5, a complete
source audit, or an assertion of operational readiness.
