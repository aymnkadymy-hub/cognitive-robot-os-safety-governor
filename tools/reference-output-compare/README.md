# Reference output comparator (standalone text-only QA)

Compare explicitly supplied UTF-8 text reference, observed-output and negative-control files. This does **not** launch a program or simulation, verify a real experiment, automate hardware, fetch data, or run contributor code. The supplied files are unverified observations; hashes identify their bytes only.

## Run

Python 3.10+, standard library only:

```sh
python3 -B reference_compare.py --mode B --reference fixtures/B_reference.txt --actual fixtures/B_actual.txt --negative-control fixtures/B_negative.txt
python3 -B -m unittest -v
```

All included fixtures are synthetic text. Use files you are authorized to compare. Files must be regular, at most 1 MiB, valid UTF-8, and contain no unsupported control characters. No subprocess, network, hardware interface or executable input is accepted. Results are JSON on stdout; input contents are not echoed. The report records raw and canonical SHA-256, counts, exact scope and first mismatching compared-line position.

## Comparison scope

All modes normalize CRLF to LF and treat a single terminal newline as a line terminator, not an extra line. Interior blank lines, whitespace, order, Unicode text and every other character are retained.

- **B**: compare only ordered full lines whose text begins exactly `[eval]` or `=== environment`. Both categories must be present in reference, actual and evaluable negative control. Ignored log changes are out of scope.
- **C**: compare every ordered line, masking numeric timing slots in only these four exact line shapes: memory recall per-call with effective_limit/CAP/DIM; memory update per-call with record_incident; table row's `recall ... ns` slot; the exact full guard decision range label. Formatting padding within the timing slot is normalized, but all other fields and text including CAP, DIM, N, entry counts, memory bytes/KB, suffixes and unmarked timing text remain. No designated timings is incomplete/unusable, not a match. A literal marker in raw text cannot stand in for a genuinely recognized timing field.
- **D/F**: compare full ordered lines, with only line-ending/terminal-newline normalization. No line filtering, tag dropping or timing normalization.

Mode C deliberately does not assess timing or performance. All modes are a text comparison with explicitly narrow scope, not a reproduction or validation of real behavior.

## Status

| Status | Meaning | Exit |
|---|---|---|
| PASS | Usable nonempty reference and actual match under this scope, and a usable negative-control file differs under this same scope | 0 |
| FAIL | Usable baseline mismatch, or provided negative control is ineffective because its compared content matches the reference | 1 |
| INCOMPLETE | Actual/control evidence is missing or unusable, including empty output or absent required B/C markers; no passing claim | 2 |
| INVALID_INPUT | Malformed/oversized/unreadable file or unusable reference | 2 |

The negative control is **text supplied by the caller**, not a mutation run. If the baseline is already mismatching, a different control cannot establish comparator sensitivity. Changes restricted to ignored lines (B) or masked timings (C) are ineffective controls and cannot produce PASS.

The four example JSON reports in the separately packaged verification evidence were generated from the fixture files only. The comparator neither verifies the origin of those files nor infers simulation execution, safety, performance or real-world correctness.

## Contribution and verification

The modular evidence-tooling idea was motivated by [JorgeGBeltre's PR #3](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/3). The standalone implementation was developed in the selective review candidates [#4](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/4) and [#5](https://github.com/aymnkadymy-hub/cognitive-robot-os-safety-governor/pull/5); their thirteen comparator paths had identical blob IDs. This isolated extraction does not integrate the full architectural proposal or its runtime changes. On 30 December 2026, all 14 unit tests and four synthetic command-line fixture comparisons passed in a separate cloud workspace. The workflow checks the unit tests independently.
