# V2 regression observations

These are owner V2 observations, not scientific ground truth or a replacement for historical `results/reference` or `results/v2`.

The exact public V2 revision measured was `d2f3ad3d0c9b888cd25d61129dcd31b2d0837220`. The separate clean cloud build used Rust 1.101.0, a locked dependency graph, host release mode with LTO disabled, and command `cargo run --locked --offline --release -p <crate>` for B/sil-eval, C/sil-experiments, D/sil-ablation, F/sil-stress. Each run exited zero. Raw output contains run-dependent time measurements; the comparator's mode C masks narrowly identified timing values only.

Historical V1 references and actual original V2 match in B and D within their comparison scope. V2 C differs in the reported memory size and two false-positive rows, and V2 F differences occur in two displayed values. These differences were observed before changes in the candidate V2 branch. This proves historical incompatibility of the reference on those observed values, not correctness of either revision. Do not overwrite V1 records to obtain a passing status.

A comparator pass only indicates regression parity with the recorded V2 output within the chosen text comparison scope. A separate deliberately changed text negative control must be detected; this does not establish an actual implementation mutation executed. Any genuine change to the intended algorithms requires a new requirement, independent oracle or formal obligation, and new independently documented evidence. Do not update recorded baseline just to make CI green.
