# Current verification tool availability

Cloud proof execution: installed system Z3 library 4.13.3.0, invoked via ctypes; exact mathematical obligations and controls verified and independently reproduced. Rust 1.101.0 compiler confirmed via the isolated toolchain, and test executable ran.

Lean 4: independent reviewer checked cloud availability, no lean/elan binary. Official GitHub API metadata for stable 4.37.1 linux x86_64 asset `lean-4.37.1-linux.tar.zst`: size 661,235,214 bytes, SHA256 `dd354d8f12414de3ca9c53290c70c38f4272bd6d6c9b659da24fd3438873bea1`. Bounded official download timed out connecting to github.com (curl exit 28); API retry timed out. No asset or Lean proof executed. This is blocked/not-run, not a failed theorem. No use of the user's laptop. Lean proof results must not be claimed until its checker actually accepts the exact theorem.

Kani, Verus, Rocq, Dafny, Isabelle, cvc5 and TLA+ executables were not found on the current cloud PATH; no result is asserted for them.
