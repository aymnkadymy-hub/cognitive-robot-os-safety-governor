# Formal evidence receipt index

The selective candidates [#4](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/4) and [#5](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/5) contain historical evidence at distinct source revisions. Keep those archives pinned rather than copying their receipts to a different branch.

| Artifact | Main-based candidate | V2-based candidate |
| --- | --- | --- |
| Historical checksum manifest | [Exact #4 manifest](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/blob/1b1702f4b19bb7536a3bc2d3f0499521e8f35e68/verification/formal-math/SHA256SUMS) | [Exact #5 manifest](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/blob/7d6a7bb9248e53e8c57a576f6e4b708550bb094d/verification/formal-math/SHA256SUMS) |
| SMT receipt | [#4 SMT results](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/blob/1b1702f4b19bb7536a3bc2d3f0499521e8f35e68/verification/formal-math/SMT-RESULTS.txt) | [#5 SMT results](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/blob/7d6a7bb9248e53e8c57a576f6e4b708550bb094d/verification/formal-math/SMT-RESULTS.txt) |
| Rust receipt | [#4 Rust results](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/blob/1b1702f4b19bb7536a3bc2d3f0499521e8f35e68/verification/formal-math/RUST-RESULTS.txt) | [#5 Rust results](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/blob/7d6a7bb9248e53e8c57a576f6e4b708550bb094d/verification/formal-math/RUST-RESULTS.txt) |
| Tool availability | [#4 tool notes](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/blob/1b1702f4b19bb7536a3bc2d3f0499521e8f35e68/verification/formal-math/TOOL-AVAILABILITY.md) | [#5 tool notes](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/blob/7d6a7bb9248e53e8c57a576f6e4b708550bb094d/verification/formal-math/TOOL-AVAILABILITY.md) |

Both manifests list eight files, five matching rows and three differing layout-related rows. Neither covers the later LE32 script. This is a check of the archived manifest declarations, not a new validation of every artifact or source correspondence. The tool notes report an unsuccessful Lean download and other unavailable tools; these are not failed theorems, nor verified runs.

## Current extraction

The abstract collection and modular arithmetic model originated in the selective candidates' `prove.py`; it is not a claim that Jorge's PR directly authored that script. The separate [current model](prove_collection_affine.py) preserves the abstract formulas while removing dependence on a particular candidate source path and adding two SAT sensitivity witnesses. It does not prove the original implementation.

Cloud run on 30 December 2026, Z3 4.13.3.0: five negated mathematical claims UNSAT, six expected controls SAT. Normal and optimized Python produced identical output; an intentionally wrong expected status was rejected under optimization. See [recorded transcript](COLLECTION-AFFINE-RESULTS.txt) and [proposition ledger](PROPOSITION_LEDGER.md).

Read the candidate receipts as historical observations, the current run as separate model evidence, and a future source-to-spec verification as a different obligation. Digests do not authenticate execution or prove physical behavior.
