# Classroom QEMU observation-only candidate

Not a release patch: use only on an ephemeral build copy of the existing classroom virtual cartpole. Do not apply to physical-device builds or publish to main. This injects 14 lines of diagnostic output only; existing state variables, channels, branching and control logic are untouched. Serial printing can perturb scheduling and timing, so this cannot establish original timing or safety equivalence.

Each logged send is an attempt marked immediately before the existing notification call, not independent evidence of its return. Receivers enumerate actual delivered channel indexes and the existing opaque cycle identifier. The independent checker requires exactly 1800 ordered events across 300 cycles, the normal application's completion and unchanged original application-report text. This tests observed lifecycle accounting only: there is no claim about correctness of payloads, control law, hardware, physical safety, timing or formal system proof.

The included baseline is actual existing uninstrumented QEMU serial. The checker fixtures are SYNTHETIC tests, and the positive fixture is not claimed to show an actual instrumented run. 10 corrupt controls and the real uninstrumented baseline are rejected; one synthetic complete fixture is accepted. The capture helper has a two-line synthetic byte-preservation fixture.

The actual candidate must be compiled and run in isolated QEMU mode, then verified against raw serial and process exit. Preserve the original successful report separately and capture exact source/build/image receipts. No operational deployment.
