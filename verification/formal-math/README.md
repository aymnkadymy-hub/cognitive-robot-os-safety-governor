# Reading and checking formal evidence

The repository uses multiple forms of evidence. A successful host test describes an observed run. A successful SMT query rules out counterexamples to an encoded model under its assumptions. A source-to-spec proof requires a demonstrated connection to the implementation. The latter and physical validation are not established by these standalone models.

Start with the [proposition ledger](PROPOSITION_LEDGER.md), which records individual obligations and open correspondence questions.

## Run the symbolic checks

Use Python 3 and the Z3 shared library `libz3.so.4`. The GitHub workflow runs these scripts separately from the Rust host tests.

```sh
python3 verification/formal-math/prove_le32.py
python3 verification/formal-math/prove_chunk_partition.py
python3 verification/formal-math/prove_encoding_injective.py
python3 verification/formal-math/prove_evidence_logic.py
python3 verification/formal-math/prove_collection_affine.py
```

- [LE32 encoding and reconstruction](LE32.md): three abstract obligations, two SAT controls.
- [Chunk partition arithmetic](prove_chunk_partition.py): four abstract index obligations and four SAT controls.
- [Encoding injectivity](prove_encoding_injective.py): two separate integer and bit-vector models. Removing the highest byte permits a collision, as the two SAT controls demonstrate.
- [Propositional evidence labels](prove_evidence_logic.py): two consistency implications, two SAT examples and an independent exhaustive truth table over 256 Boolean assignments. This is an executable definition check, not a proof that evidence is authentic or that a runtime system enforces the labels.

- [Bounded abstract collection and fixed modular projection](prove_collection_affine.py): five abstract obligations and six SAT controls, extracted from the selective candidate evidence and extended with two explicit failure-sensitivity controls. See the [receipt index](RECEIPTS.md).

The encoding-injectivity and evidence-label scripts were run on Z3 4.13.3.0 in isolated cloud storage; normal and optimized output matched. A genuinely completed Codex CLI text review suggested the injectivity property. Astra independently reviewed the mathematical reasoning. Neither review is an implementation proof.

## Choosing methods

| Question | Method and source | How to interpret it |
| --- | --- | --- |
| Is the encoded Boolean or arithmetic formula valid? | [Z3](https://github.com/Z3Prover/z3) and [de Moura and Bjørner, Z3: an efficient SMT solver (2008)](https://www.microsoft.com/en-us/research/publication/z3-an-efficient-smt-solver/) | UNSAT for a negated property in a stated domain; SAT supplies a counterexample. |
| Does a compatible Rust function satisfy an assertion for the covered input domain? | [Kani](https://github.com/model-checking/kani) and [Kani: A Model Checker for Rust](https://arxiv.org/abs/2607.01504) | Check the actual harness, assumptions, coverage and resource results. An existing harness is not a verified run. |
| Can an executable Rust implementation meet explicit specifications? | [Verus](https://github.com/verus-lang/verus), [Linear Ghost Types paper](https://arxiv.org/abs/2303.05491), [Creusot](https://github.com/creusot-rs/creusot) | Evaluate language coverage and source correspondence, not just solver success. |
| Can we check mathematical induction or a functional model interactively? | [Lean 4](https://github.com/leanprover/lean4), [Lean 4 paper (2021)](https://lean-lang.org/papers/lean4.pdf), [Aeneas](https://github.com/AeneasVerif/aeneas) | Keep proof-assistant definitions and any translation assumptions explicit. |
| Can a finite abstract software workflow have an invalid transition or deadlock? | [TLA+](https://github.com/tlaplus/tlaplus), [public examples](https://github.com/tlaplus/Examples) | A model check depends on the state space, configuration and abstraction. |
| Would the tests notice a small incorrect change? | [cargo-mutants](https://github.com/sourcefrog/cargo-mutants), [Just et al., Are Mutants a Valid Substitute for Real Faults? (2014)](https://homes.cs.washington.edu/~rjust/publ/mutants_real_faults_fse_2014.pdf) | Mutation testing measures detection of artificial changes. It is not a proof of correctness or all real faults. |
| What are the boundaries of a verified kernel's guarantees? | [seL4 proof assumptions](https://sel4.systems/Verification/assumptions.html) | Explicitly identify what theorem, configuration and assumptions are covered. A kernel proof does not establish all application or physical behavior. |

Only the Z3 models and the described tests have been executed for this review. The other tools are candidates for subsequent scoped evaluation; no verification or certification is claimed for them.

## Review rule

Write a proposition with a domain and expected condition, show the exact source or specification it concerns, attempt to construct a counterexample, and record both the result and its limitations. Keep historical references intact. A documentation claim, software test, mathematical model, source refinement, and physical experiment need different evidence. Do not declare a proposition established solely because a model or implementation matches an older output.
