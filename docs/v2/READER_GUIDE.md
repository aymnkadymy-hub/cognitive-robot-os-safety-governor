# Reading and checking the v2 research

Start with the [protocol](PROTOCOL.md) and [addendum](PROTOCOL-ADDENDUM-2026-10-28.md). The addendum records choices informed by development results; it does not replace the original protocol. The reported seed range is 1000..1030, while quick development checks use 0..3, which are disjoint.

## Find the evidence

- [Recorded E1–E7 and E1FP files](../../results/v2/): per-seed outputs, recorded revision and historical test logs. The [revision file](../../results/v2/REVISION) preserves its original identifier; do not reinterpret it as the head of a later branch.
- [Separate E8 analysis](../../results/v2-posthoc/): post-hoc work, not part of the originally registered run.
- [Earlier paper reference outputs](../../results/reference/): kept for the earlier study. They are not observations from the v2 experiment design.

Follow [the benchmark entry point](../../sim/sil-bench2/src/main.rs) and its [argument parser](../../sim/sil-bench2/src/cli.rs) to the software experiment source. [The host protocol model](../../sim/sil-protocol/) and [versioned ABI source](../../components/reflex-abi/src/v2.rs) are separate software artifacts. A host pass or source inspection does not demonstrate a booted target, hardware performance or formal proof completion.

## A development-only check

In a clean copy of the repository, with the Rust toolchain and dependencies available, select a fresh output directory. The original committed results should remain unchanged.

```sh
out=$(mktemp -d)
cargo run --locked --release -p sil-bench2 -- --quick --exp E1,E6 --out-dir "$out"
```

This uses the disjoint development-seed range; it does not repeat the reported 30-seed study. The [selective-upgrade receipt](../SELECTIVE_UPGRADE.md) describes a particular checked candidate and its non-LTO host checks, not proof of all experiments or platforms. Timing depends on the host and configuration.

Read the protocol's scope and limitations before comparing a new output to an archived result. Retain prior outputs and cite the exact source revision and run configuration for every new claim.

For reproducibility of the older B/C/D/F programs on V2, see the [version-specific observation ledger](../../verification/v2-regression/README.md). For scoped mathematical evidence, see the [formal evidence ledger](../../verification/formal-math/README.md); model checks are not implementation or physical validation.
