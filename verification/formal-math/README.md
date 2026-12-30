# Formal evidence and standards applicability

30 December 2026. Cloud-only pilot; not a product certification or whole-system proof.

## Requirements and evidence ledger

| ID | Requirement (project-defined) | Design / source | Independent evidence | Status |
|---|---|---|---|---|
| MATH-001 | The shared arithmetic step equals the low 64 bits of its widened affine expression for every unsigned 64-bit input. | Reviewed `sim/common/lcg_step.rs`, exact source checked directly by the repository-local driver and SHA recorded in output. | Z3 bit-vector counterexample query UNSAT; changed expression SAT; compiled Rust unit tests. | Model checked; Rust refinement not established. |
| QA-001 | Abstract collection capacity is preserved and preexisting prefix unchanged, with full collection a no-op and accepted append stored. | Abstract independent mathematical collection, not production source. | Four SMT counterexample queries UNSAT under stated assumptions; two reachable-state checks SAT; missing guard counterexample SAT. | Model checked only. |
| DATA-001 | Under declared 4/20 or 8/24 byte header/stride layouts, count 0..512 and exact length, every selected four-byte field stays within its record and file; size fits u32. | Candidate decoder `sim/sil-coverage/src/main.rs` (pinned hash in LAYOUT-SOURCE-SHA256.txt). | Three SMT negations UNSAT; reachable empty and largest V2 record SAT; truncated payload without exact length guard SAT. Focused actual decoder suites: 7/7 each on main and V2, including malformed input. | Model checked; actual parser tested; no code refinement, float validity, importer correctness or physical proof. |
| DATA-002 | For every unsigned 32-bit value, the four little-endian bytes each lie in 0..255, and reconstruction preserves the value in the integer and bit-vector models. | Independent `prove_le32.py` mathematical model, not a production implementation. | Three UNSAT counterexample queries; maximum-value reachability and reversed-byte-order counterexample both SAT; repeated with identical outcomes in Z3 4.13.3.0. | Model checked only; no source refinement or physical behavior established. |
| QA-002 | Historical regression evidence must not be treated as a correctness specification. | Existing published references retained; version-specific evidence separately identified. | Prior original V2 observation differs from V1 C/F reference; review gate must disclose drift rather than change historical data. | Open. |
| QA-003 | A claim of successful simulation must specify objective, boundary assumptions, measured result and unverified conditions. | Prior run receipts; no physical validation. | Prior cartpole trace records goal-tracking discrepancy despite balance; historical PASS cannot establish tracking. | Open. |

Run `python3 verification/formal-math/prove.py` from the repository root on the cloud host with libz3.so.4. Python invokes the installed Z3 4.13.3.0 library directly. Solver input is explicit SMT-LIB. The independent reviewer and root reproduced the same output. `UNSAT` means no counterexample in the encoded mathematical domain, not verified Rust compilation, physical-world safety, or independent checking of a solver certificate. Negative controls and reachable preconditions must remain present. `UNKNOWN` or timeout must not be counted as success.

## Standards adoption, not compliance claims

Immediate process priorities:
- [NASA NPR 7150.2D chapter 4](https://nodis3.gsfc.nasa.gov/displayDir.cfm?Internal_ID=N_PR_7150_002D_&page_name=Chapter4) and [NASA-STD-8739.8B](https://standards.nasa.gov/standard/nasa/nasa-std-87398): explicit requirements, traceability, independent assurance and change evidence.
- [NASA SWE-052](https://swehb.nasa.gov/spaces/SWEHBVD/pages/102695427/SWE-052%2B-%2BBidirectional%2BTraceability) and [SWE-194](https://swehb.nasa.gov/spaces/SWEHBVD/pages/102695529/SWE-194%2B-%2BDelivery%2BRequirements%2BVerification): map each requirement to its implementation and verification result and vice versa. The ledger above begins this practice.
- [JPL Power of Ten](https://spinroot.com/gerard/pdf/Power_of_Ten.pdf): apply its intent to Rust rather than copying C-specific rules. Prefer understandable control flow, controlled complexity, explicit handling and compiler/static checks. Do not pretend Clippy establishes formal correctness.
- [IEEE 1012-2024](https://standards.ieee.org/ieee/1012/7324/) and [ISO/IEC/IEEE 29148:2018](https://www.iso.org/standard/72089.html): independent V&V scope and testable requirements. Use independent oracles and keep assumptions in every proof.
- [ISO/IEC/IEEE 42010:2022](https://www.iso.org/standard/74393.html): architecture descriptions separated into clear viewpoints rather than monolithic claims.
- [ISO/IEC/IEEE 12207:2026](https://www.iso.org/standard/90219.html), [ISO/IEC 25010:2023](https://www.iso.org/standard/25010), and [ISO/IEC/IEEE 29119-2:2021](https://www.iso.org/standard/79428.html): development lifecycle, product quality and test processes.

Domain references are scope checks, not a claim of compliance: [IEC 61508-3](https://webstore.iec.ch/en/publication/5517), [ISO 12100:2010](https://www.iso.org/standard/12100), [ISO 13849-1:2023](https://www.iso.org/standard/73481.html), [ISO 10218-1:2025](https://www.iso.org/standard/73933.html) and [ISO 13482 service robots](https://www.iso.org/standard/83498.html). Product-specific applicability requires a defined intended use and specialist assessment. Public abstracts were consulted, not paid full texts; no certification. For operating-system guarantees, [seL4 proof assumptions](https://sel4.systems/Verification/assumptions.html) clarify that kernel theorems depend on exact configuration and assumptions and do not prove application or physical behavior.

## Next steps

Use Lean or Rocq for independent mathematical definitions and induction; Kani for compatible bounded Rust implementation checks; Verus or Dafny for expressive specifications, clearly distinguishing an independent specification from proof of production Rust; TLA+ for software workflow models; Isabelle/HOL for understanding existing seL4 proof ecosystem. No claim that these are installed or have verified the project. Prioritise checking source-to-spec correspondence and collecting real counterexamples, not a high count of successful tests.


The separate `python3 verification/formal-math/prove_layout.py` checks ordinary serialization arithmetic with exact length, valid record index and four declared field offsets. It uses mathematical integers; the bounded maximum length fits u32, but this is not an end-to-end Rust proof. The negative control has a modeled field ending one byte past the shorter payload. Actual software checks ran both candidate decoder test suites separately.

Run `python3 verification/formal-math/prove_le32.py` with `libz3.so.4`. The encoded domain covers all 2^32 unsigned values, not a sampled test set. The two SAT controls establish reachability and sensitivity to byte order. These checks are independent mathematical obligations; they do not validate a specific Rust decoder, hardware, or the full system.
