# Selective architecture upgrade (review candidate)

This branch starts from the public v2 research snapshot; it is not a merge of the external pull request. It preserves historical research outputs and existing module paths.

## Included changes

- Centralize duplicated Cargo dependency declarations without changing resolved packages, features, paths, or the lockfile beyond the separately documented dependency backport on the release base. Existing public crate names and paths remain unchanged.
- Use the already-existing public v2 numerical-library correction for host/no-std square-root consistency where the release base lacked it. Preserve the existing memory iteration and lane reduction order, with a bounded differential regression test.
- Extract identical dense-layer and activation arithmetic into a small no_std shared library; retain existing crate names, private wrappers, public APIs, weight data, and exact loop/activation order. A synthetic bit-level parity suite checks the old helper forms, not robot behavior.
- Add a standalone, non-executing reference text comparator that distinguishes selected or normalized comparisons from actual reproduced trials.

The external contribution in [PR #3](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/3) motivated a more modular dependency organization and better evidence tooling. Its full refactor has not been integrated. Attribution here concerns the reviewed ideas, not a claim that the contributor wrote every change on this branch.

The v2 candidate also fixes inherited format/lint issues in the existing software-only experiment harness. One assignment reuses an existing allocation; archived experiments and their reference data are preserved, and timing or reproduction equivalence must be measured independently.

## Explicitly outside this candidate

No hardware changes, target-system execution, or new physical-safety claim. A compact weight representation has been independently compared at the data level, but the API-preserving candidate had slower measured standalone compilation; it is not automatically adopted. Structural and runtime proofs for any new architecture have not been demonstrated. No experiment reference outputs are changed to fit a new result.

## Review sequence

Review the changed manifests, numerical-library regression and tool fixtures separately. Check exact source revision and locked dependency graph, then format, host build, lint, tests, and recorded comparison scope. Keep experimental results distinct from historical manuscript assertions. Target-specific verification is a separate gate; a host pass is not evidence of hardware validation.

## Verification receipt for the v2-based candidate

On a distinct clean cloud build target with Rust 1.101.0, formatting, default locked workspace check, Clippy with warnings denied, and 17 selected static `aarch64-unknown-none` library checks passed. The locked release functional suite with LTO disabled passed 218 tests, 0 failures, 1 ignored. No custom seL4 target boot or physical validation was performed.

The original public v2 and this candidate were compiled separately with clean distinct targets, then run with `--quick --exp E1,E6` and separate output directories (development seeds, not the paper's final seed range). Their E1 and E6 CSVs are byte-identical. This checks sampled functional parity, not all E1–E8 experiments, timing or physical performance.

- E1.csv SHA-256: 288282f671450f9948e6735c05763daec528c37c02d2b4065df7bf0057d3e047
- E6.csv SHA-256: ba2ee977e81cdbed52a8009605d2f9759ec466dda3314611d3d8eee5a184ce0d
