# Selective architecture upgrade (review candidate)

This branch starts from the current release baseline; it is not a merge of the external pull request. It preserves historical research outputs and existing module paths.

## Included changes

- Centralize duplicated Cargo dependency declarations without changing resolved packages, features, paths, or the lockfile beyond the separately documented dependency backport on the release base. Existing public crate names and paths remain unchanged.
- Use the already-existing public v2 numerical-library correction for host/no-std square-root consistency where the release base lacked it. Preserve the existing memory iteration and lane reduction order, with a bounded differential regression test.
- Extract identical dense-layer and activation arithmetic into a small no_std shared library; retain existing crate names, private wrappers, public APIs, weight data, and exact loop/activation order. A synthetic bit-level parity suite checks the old helper forms, not robot behavior.
- Add a standalone, non-executing reference text comparator that distinguishes selected or normalized comparisons from actual reproduced trials.

The external contribution in [PR #3](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/3) motivated a more modular dependency organization and better evidence tooling. Its full refactor has not been integrated. Attribution here concerns the reviewed ideas, not a claim that the contributor wrote every change on this branch.

## Explicitly outside this candidate

No hardware changes, target-system execution, or new physical-safety claim. A compact weight representation has been independently compared at the data level, but the API-preserving candidate had slower measured standalone compilation; it is not automatically adopted. Structural and runtime proofs for any new architecture have not been demonstrated. No experiment reference outputs are changed to fit a new result.

## Review sequence

Review the changed manifests, numerical-library regression and tool fixtures separately. Check exact source revision and locked dependency graph, then format, host build, lint, tests, and recorded comparison scope. Keep experimental results distinct from historical manuscript assertions. Target-specific verification is a separate gate; a host pass is not evidence of hardware validation.

## Verification receipt for the main-based candidate

Rust 1.101.0 on an isolated Linux host: formatting, locked workspace check, Clippy with warnings denied, and static `aarch64-unknown-none` compilation of 17 selected libraries passed. The host release functional suite with LTO disabled passed 130 tests, 0 failures, 1 ignored. An earlier default-LTO build of an earlier candidate timed out during compilation; it is not a failed test or a verified run. No custom seL4 target boot or hardware test was performed.

The four owner software-in-the-loop binaries B, C, D and F were actually run with the same host release non-LTO settings. All four reference comparisons passed under the comparator's explicitly defined scope: B tagged lines only, C normalized designated timing slots, D/F ordered lines with normalized terminators. Each used a differing text negative control; the controls validate comparator sensitivity, not physical performance. Timing, target execution, independent theorem-prover runs, and any claim about physical robots remain outside this receipt.
