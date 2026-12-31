# Verification ledger: claims, tests and proof harnesses

This ledger connects implementation-level research claims to the tests and proof harnesses that are available.

1. **Property tests** (`proptest`): exercise invariants on sampled inputs. A passing test
   does not establish a universal theorem. Run with stock `cargo test`.
2. **Kani proof harnesses** (`#[kani::proof]`): define bounded model-checking obligations over
   symbolic inputs and require the [Kani](https://model-checking.github.io/kani/) verifier.

**Evidence status:** committed reference logs are available for the three host test crates listed
in the reproduction section. The current [CI workflow](../.github/workflows/ci.yml) runs host
tests but does not invoke Kani. There is no committed Kani result log or interactive-prover
development in this checkout. The table identifies tests and intended proof obligations, not
independently completed proofs. The theorem labels refer to the mathematical claims and assumptions
in [`FORMAL_GUARANTEES.md`](FORMAL_GUARANTEES.md).

Separate [mathematical models](../verification/formal-math/README.md) check explicit abstract
obligations and counterexample controls. [Passive simulator evidence](../verification/simulator-evidence/README.md)
checks independent synthetic observations and their recording integrity, not CROS execution.
Neither establishes that the implementation refines its formal specification.

## Claims and available evidence

| Claim (see FORMAL_GUARANTEES.md) | Property tests | Kani proof obligation (harness) |
|---|---|---|
| **Thm 1:** envelope containment `a* ∈ B0` | `never_exceeds_static_envelope`, `proptests::effective_limit_within_static`, `proptests::preload_clamps_to_envelope` (safety-memory) | `safety-memory::proof_effective_limit_within_static`; `reflex-abi::proof_enforce_limit_within_envelope`; `brain-os-abi::proof_enforce_limits_bounds_finite` |
| **Thm 2:** monotone tightening | `incident_tightens_its_region`, `monotone_tightening_only`, `proptests::record_incident_only_tightens`, `transfer_makes_fresh_memory_cautious` (safety-memory) | The static-ceiling harness bounds the result; it is not a proof of monotone tightening across updates. Separate OOD/evasion harnesses cover their own local tighten-only obligations. |
| **Thm 3:** verification preservation | `golden_bits_effective_limit`, `audit_no_nondeterministic_math` (safety-memory). A source-level audit for selected nondeterministic constructs and a reference-bit regression; neither proves kernel verification preservation. | No dedicated harness listed (the underlying bound `Λ ≤ L0` is the obligation of `proof_effective_limit_within_static`) |
| **Thm 4:** clearance braking barrier | `braking_guarantee_never_violates`, `bad_brain_kept_safe_in_sim`, `zero_speed_at_or_inside_margin`, `proptests::safe_speed_*`, `proptests::braking_guarantee_never_violates` (clearance-guard) | `clearance-guard::proof_safe_speed_zero_within_margin`; `reactive-evasion::proof_safe_approach_stops_at_margin` |
| **Thm 5′:** bounded relaxation floor `L_floor ≤ Λ ≤ L0` | `evidence_based_forgetting_recovers_then_never_exceeds`, `new_incident_resets_evidence`, `proptests::forgetting_preserves_ceiling` (safety-memory) | `safety-memory::proof_effective_limit_within_static` (cap at `L0` holds under relaxation) |
| Memory bound `\|M\| ≤ CAP` | `proptests::count_never_exceeds_cap` (safety-memory) | `safety-memory::proof_count_within_cap` |
| Learned risk ≤ envelope | `never_exceeds_static_envelope`, `proptests::safe_bound_never_exceeds_static`, `proptests::risk_finite_in_unit_interval`, `generalizes_to_unseen_values` (safety-model) | None listed |
| OOD gate tightens only | (safety-memory tighten-only tests apply) | `ood-detector::proof_tighten_if_ood_never_raises_bound`, `ood-detector::proof_zero_distance_at_mean` |
| Brain-stall → stop / watchdog | (sim `sil-experiments §8`; seL4 `sel4-guard-pd`) | `brain-os-abi::proof_govern_stops_on_stall`, `reflex-abi::proof_heartbeat_stalled_correct` |
| IMU filter stays finite | (imu-filter property tests) | `imu-filter::proof_update_stays_finite` |

## Test inventory (listed crates)

These counts describe the test declarations and harnesses in the listed crates. Only recorded or newly observed results establish that a test has passed.

| Crate | `#[test]` | proptest blocks | Kani harnesses |
|---|---|---|---|
| `safety-memory` | 14 | 3 | 2 |
| `clearance-guard` | 13 | 7 | 1 |
| `safety-model` | 7 | 1 | 0 |
| `ood-detector` | 8 | 1 | 2 |
| `imu-filter` | 7 | 1 | 1 |
| `reactive-evasion` | 4 | 0 | 2 |
| `reflex-abi` | 8 | 5 | 2 |
| `brain-os-abi` | 9 | 4 | 2 |

## How to run

The commands below are part of the existing host test and optional verifier workflow. A successful host test run is not a completed Kani proof run.

```sh
# Host property tests (sampled invariants):
(cd components/safety-memory   && cargo test --release)   # → 14 passed
(cd components/clearance-guard && cargo test --release)   # → 13 passed
(cd components/safety-model    && cargo test --release)   # →  7 passed
# …and ood-detector, imu-filter, reactive-evasion, reflex-abi, brain-os-abi

# Run optional Kani harnesses (requires `cargo install --locked kani-verifier && cargo kani setup`):
(cd components/safety-memory   && cargo kani)
(cd components/clearance-guard && cargo kani)
(cd components/ood-detector    && cargo kani)
```

Reference test logs are committed under
[`results/reference/A-proptest-*.txt`](../results/reference/).

## The nondeterministic-math audit
Several crates include an `audit_no_nondeterministic_math` test that scans the source to forbid
constructs that would make outputs platform- or order-dependent (e.g. unordered float reductions).
This source-level check helps detect selected sources of nondeterminism. It does not establish
bit-for-bit equality across toolchains or prove the kernel-side claim (Thm 3).
