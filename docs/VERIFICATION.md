# Verification Ledger — each theorem ↔ its machine-checked evidence

Two complementary, runnable forms of evidence back the formal claims:

1. **Property & boundary tests** (`#[test]` + `proptest`): each invariant — including fail-closed `NaN`/`±Inf` injection, CRC-32 persistence integrity, static RAM budgets, and 3-page seL4 XML capability isolation — is checked automatically with stock `cargo test --workspace`.
2. **Kani proof harnesses** (`#[kani::proof]`): bounded model-checking proofs over symbolic inputs (`cargo kani`).

> **Honest scope:** these are *machine-checked* (model checking + property-based), **not** an interactive-prover proof (Coq/Isabelle); see [`FORMAL_GUARANTEES.md`](FORMAL_GUARANTEES.md) §7.4.

## Theorem & Architectural Boundary ↔ Evidence

| Guarantee (see FORMAL_GUARANTEES.md & GOVERNOR_CONTRACT.md) | Unit / Property / Integration tests | Kani proof harness |
|---|---|---|
| **Thm 1** — envelope containment `a* ∈ B0` & fail-closed `NaN` | `never_exceeds_static_envelope`, `nonfinite_state_and_commands_fail_closed`, `proptests::effective_limit_within_static` (`safety-memory`); `enforce_limits_and_govern_are_fail_closed_on_nan_inf_and_stall`, `proptests::enforce_limits_always_finite_for_any_f32` (`governor-abi`) | `safety-memory::proof_effective_limit_within_static`; `governor-abi::proof_enforce_limit_within_envelope` |
| **Thm 2** — monotone tightening | `incident_tightens_its_region`, `monotone_tightening_only`, `proptests::record_incident_only_tightens`, `transfer_makes_fresh_memory_cautious` (`safety-memory`) | `safety-memory::proof_effective_limit_within_static` |
| **Thm 3** — verification preservation & deterministic math | `golden_bits_effective_limit`, `audit_no_nondeterministic_math` (`safety-memory`, `clearance-guard`, `safety-model`, `ood-detector`, `imu-filter`); `nonfinite_vector_does_not_poison_memory_and_no_std_math_is_unified` (`neural-memory`) | `safety-memory::proof_effective_limit_within_static` |
| **Thm 4** — clearance braking barrier & `NaN` stop | `braking_guarantee_never_violates`, `bad_brain_kept_safe_in_sim`, `nan_and_nonfinite_inputs_fail_closed_to_zero`, `proptests::*` (`clearance-guard`); `nonfinite_inputs_fail_closed_to_zero` (`reactive-evasion`) | `clearance-guard::proof_safe_speed_zero_within_margin`; `reactive-evasion::proof_safe_approach_stops_at_margin` |
| **Thm 5′** — bounded relaxation floor `L_floor ≤ Λ ≤ L0` | `evidence_based_forgetting_recovers_then_never_exceeds`, `new_incident_resets_evidence`, `proptests::forgetting_preserves_ceiling` (`safety-memory`) | `safety-memory::proof_effective_limit_within_static` |
| **Assumption (A2)** — seL4 single-writer MMU isolation & 3-PD reflex loop | `microkit_system_descriptions_enforce_least_privilege_single_writer_shm`, `forbid_unsafe_code_is_enforced_outside_mmio_and_sel4_entrypoints`, `full_3pd_isolated_shm_closed_loop_balances_and_catches_brain_stall` (`contextual-guard`); `seqlock_frames_roundtrip_and_detect_odd_torn_writes` (`governor-abi`) | `governor-abi::proof_govern_stops_on_stall` |
| Memory bound `|M| ≤ CAP`, static RAM (`2080 B`), & `SMEM` CRC-32 | `proptests::count_never_exceeds_cap`, `export_and_import_reject_undersized_and_corrupted_buffers` (`safety-memory`); `static_ram_and_ipc_page_budgets_hold` (`contextual-guard`) | `safety-memory::proof_count_within_cap` |
| OOD gate tightens only & flags `NaN` | `nonfinite_inputs_flag_ood_and_fail_closed`, `proptests::tighten_if_ood_never_raises_bound` (`ood-detector`) | `ood-detector::proof_tighten_if_ood_never_raises_bound`, `ood-detector::proof_zero_distance_at_mean` |
| Typed physical state & hardware driver fail-closed PWM | `balance_state_unifies_coordinate_conventions_without_index_confusion` (`governor-abi`); `real_body_maps_imu_pitch_to_theta_slot_not_cart_x`, `duty_maps_magnitude` (`pi4-body`) | `imu-filter::proof_update_stays_finite` |

## How to run

```sh
# All unit, property, and architectural boundary tests across the workspace:
cargo test --workspace --release

# Deterministic bit-for-bit reproduction against results/reference/{B,C,D,F}-*.txt:
python3 tools/verify_repro.py

# Optional Kani formal proofs (requires `cargo install --locked kani-verifier && cargo kani setup`):
(cd governor/safety-memory   && cargo kani)
(cd governor/clearance-guard && cargo kani)
(cd governor/ood-detector    && cargo kani)
(cd abi/governor-abi         && cargo kani)
```
