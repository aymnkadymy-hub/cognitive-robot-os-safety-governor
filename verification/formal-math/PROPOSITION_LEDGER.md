# Proposition and evidence ledger (initial review)

This is a growing audit of claims, not a declaration that the repository is mathematically verified. Source snapshot: `2e5b1558376accf377a8be45206a22418f87c83f` (main before the review). Every claim needs its own identifier, precise proposition, assumptions, source revision, independent evidence and disposition. A failed or unknown solver result does not count as proof. A sampled test is not a proof of all cases. A source statement, command, comment or specification may require several distinct propositions; not every program statement is itself a Boolean proposition.

Status terms:
- **Model proved:** the solver returned UNSAT for the negation under explicit mathematical assumptions, with SAT controls checked. This does not establish source refinement.
- **Tested:** an identified program/fixture was executed and the result observed, limited to those cases.
- **Counterexample:** a witness contradicts a particular formal claim under its own assumptions.
- **Documented:** evidence of what a document or archive reports, not verification of its underlying claim.
- **Unverified:** the necessary evidence is absent or has not been checked.
- **Out of scope:** not established by these models or host tests.

## Mathematical obligations

These are standalone integer and bit-vector models. Their connection to program code is a separate, open obligation.

| ID | Proposition under assumptions | Evidence | Status |
|---|---|---|---|
| LE32-01 | For unsigned 32-bit integer x, every modeled byte is between 0 and 255. | `prove_le32.py`, negated range UNSAT | Model proved |
| LE32-02 | Four positional bytes reconstruct x in the same integer domain. | Negated integer roundtrip UNSAT | Model proved |
| LE32-03 | Zero-extended non-overlapping 8-bit fields reconstruct any modeled 32-bit bit vector. | Negated bit-vector roundtrip UNSAT | Model proved |
| LE32-04 | Equality of all modeled 32-bit fields implies equality of the bit vectors. | `prove_encoding_injective.py`, negated injectivity UNSAT | Model proved |
| LE32-05 | Equality of all four modeled integer digits implies equality of the integers in [0,2^32). | Negated integer injectivity UNSAT | Model proved |
| LOGIC-01 | A proposed model-proof label entails all five defined evidence prerequisites. | `prove_evidence_logic.py`, negated implication UNSAT | Definition consistency proved; not evidence validation |
| LOGIC-02 | The proposed source-proof label entails model-proof label and correspondence and language-semantics premises. | Negated implication UNSAT | Definition consistency proved; not source proof |
| IDX-01 | With integer 0 ≤ n ≤ 2^64−1, full = n−(n mod 8) lies in [0,n]; remainder is in [0,8), full+remainder=n, full=8·(n div 8). | `prove_chunk_partition.py`, negated partition UNSAT | Model proved |
| IDX-02 | A complete chunk index and lane in their stated ranges map into the complete region, strictly below n. | Negated complete chunk index UNSAT | Model proved |
| IDX-03 | Every legal tail offset maps into [full,n). | Negated tail index UNSAT | Model proved |
| IDX-04 | Every integer index in [0,n) has exactly one *region* membership, with canonical complete or tail reconstruction. | Negated coverage/disjointness UNSAT | Model proved |
| COL-01 | For mathematical integers C ≥ 0 and 0 ≤ n ≤ C, guarded abstract append keeps its new length in [0,C]. | `prove_collection_affine.py`, negated capacity UNSAT | Model proved |
| COL-02 | For any legal prefix index 0 ≤ i < n, the modeled append preserves the previous value. | Negated prefix preservation UNSAT | Model proved |
| COL-03 | At n = C, the modeled operation leaves length and array unchanged. | Negated full no-op UNSAT | Model proved |
| COL-04 | At n < C, length increases by one and the new position reads the appended value. | Negated append UNSAT | Model proved |
| MOD64-01 | For a fixed affine mapping in the 64-bit modular domain, the low 64 bits of its zero-extended 128-bit model equal the direct 64-bit model. | Negated projection equality UNSAT | Model proved |

COL has five SAT controls: absent full guard, room and full-state reachability, deliberate legal-prefix corruption, and omitted append store with an independently different original value. MOD64 has one SAT example for an off-by-one alternative. These witnesses show sensitivity in the stated models, not every possible mutation. Arrays here are mathematical, not an actual allocation or concurrent implementation; modular projection does not establish absence of wide-integer overflow or source refinement. An independent mathematical review confirmed these scopes. Cloud Z3 4.13.3.0 normal and optimized results matched; an intentionally incorrect expected status was rejected under optimization.

LE32 has two SAT controls (maximum value reachable; one reversed-order counterexample). IDX has four SAT controls (maximum n and zero reachable; removing the strict chunk and tail bounds admits out-of-range indices 8 and 9). Astra and Claude Code Opus 4.6 independently reviewed the abstract formulas; the latter recommended the two added controls. Normal and optimized runs matched using Z3 4.13.3.0. The encoding-injectivity model has two SAT controls showing collisions when the highest byte is omitted. The evidence-label model has two SAT examples (a passing test without proof evidence, and a weakened label with missing controls); a 256-row truth table independently checks its declared definitions. These controls are not additional proofs. The IDX model does not separately prove uniqueness of arbitrary chunk/lane representations, machine overflow, floating-point equivalence, compiler behavior, or program refinement. The previous selective drafts contain other abstract model checks; their existence does not establish that they are integrated into main.

## Documentation and reproducibility claim inventory

References below identify claims in the original main snapshot, not newly executed experiments.

| ID | Source and proposition/claim | Evidence classification and remaining work |
|---|---|---|
| DOC-01 | README lines 7–18: research prototype scope | Documented; not full operating-system functionality or system proof. |
| DOC-02 | VERIFICATION lines 45–61 and results README lines 15–27: recorded experiment/test logs | Historical documented observations; check exact revision, parse logs and record fresh execution separately. |
| DOC-03 | README lines 68–72 and REPRODUCE lines 45–60: output comparison | Scope-specific tested evidence only; verify nonempty required markers, command success, digest and negative comparison. |
| DOC-04 | REPRODUCE lines 14–25: one-command coverage and counts | Documented drift; reconcile old headings with actual output rather than changing archives. |
| DOC-05 | ENVIRONMENT lines 11–19, 29–39: toolchain/seed consistency | Documented conditions, not proof of universal bit-level identity across platforms. |
| DOC-06 | README line 28 and REPRODUCE lines 58–60: timing | Reported historical observation; no universal timing bound established. |
| DOC-07 | README lines 38–44 and VERIFICATION lines 3–15, 32–34: proof inventory | Sampled host tests and Kani harnesses are distinct; no completed Kani proof log verified in the snapshot. |
| DOC-08 | README lines 42–44 and REPRODUCE lines 71–73: target/physical reports | Described only; neither target execution nor physical validity established by this ledger. |
| DOC-09 | results README lines 29–36: interpretation of archived numeric evidence | Documented; preserve archived data and distinguish later interpretation from a proof. |
| DOC-10 | README lines 90–104: timeline and rights | Metadata claims require precise records, not mathematical proof. |
| DOC-11 | VERIFICATION lines 63–67: nondeterminism audit | Source-pattern observation, not a universal determinism theorem. |
| DOC-12 | REPRODUCE lines 84–87: typical laptop runtime | Unverified performance estimate; do not report as a current measurement. |

Next audit: enumerate requirements and invariants for each relevant module at a fixed revision, break compound claims into obligations, and map every listed obligation to current code or explicitly mark its missing correspondence. Separate finite arithmetic and data-format models from executable implementation verification. Do not count tests skipped for missing prerequisites, solver timeouts, proof harness declarations, or unmeasured platform behavior as success. No assertion about complete source coverage or physical operation is made.
