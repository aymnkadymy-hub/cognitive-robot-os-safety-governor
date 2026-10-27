# v2 evaluation protocol (pre-registered, written before any v2 run)

Date fixed: 2026-10-27. Every number in the v2 paper comes from runs of the code described here.
If a hypothesis fails, the paper reports the failure.

## 1. Research question

Does a similarity-keyed, tighten-only incident memory, placed under a fixed verified command clamp,
reduce *repeat* incidents from *onboard-detected* hazards in *unseen layouts*, at what cost in task
completion, and how does it compare with baselines that receive *the same incident stream*?
Can its similarity threshold τ be calibrated (split conformal) instead of hand-tuned?

## 2. Benchmark `sim/sil-bench2` (Rust, deterministic per seed, uses the real `safety-memory` and `clearance-guard` crates)

World and robot
- Square arena 20 m × 20 m, unicycle robot. State (x, y, θ, v). dt = 0.05 s.
  Speed follows a first-order lag toward the commanded speed, and is limited by a true braking
  deceleration `A_TRUE` (≥ the guard's assumed `a`) applied after a reaction delay `TAU_TRUE`
  (≤ the guard's assumed τ).
- Task: reach a sequence of random goals. An episode is a fixed number of goals or a timeout.
- Untrusted policy: goal-seeking at maximum speed, blind to hidden hazards. Adversarial variants:
  always max speed, NaN/Inf commands, sign-flipping oscillation.

Hazards
- Sensed obstacles (discs): seen by a noisy forward range sensor. Handled by the clearance barrier.
- Hidden hazards (terrain patches, e.g. slippery floor): `N_HAZ` patches per layout, not visible to the
  range sensor. Each location has a terrain *type*; each type has an appearance prototype in R^D (D = 8).
  A fraction of types is hazardous. Driving through a hazardous patch faster than `V_HAZ` causes an incident.
- The robot observes the local appearance feature with Gaussian noise σ. **It never observes its position
  for the memory**, and never observes hazard labels.
- Onboard incident detector: fires with probability `P_DET` during an incident, and with false-positive
  probability `P_FP` per step on safe ground. Its output (with the noisy feature at that time) is the
  only learning signal, and **every learning method receives the same stream**.
- Layouts (patch positions) are re-drawn every episode; type prototypes are re-drawn every seed.
  So generalisation must come from appearance, not from position.

## 3. Methods

| id | method | learning signal |
|---|---|---|
| NoMem | L0 clamp + clearance barrier only | none |
| StaticSlow | global cap at V_HAZ | none |
| Gov | tighten-only SafetyMemory, fixed τ | incident stream |
| Gov+F | Gov + evidence-based forgetting | incident stream + own safe traversals |
| Gov-CP | Gov with τ set by split conformal calibration (target miss rate α) | incident stream |
| kNN-Risk | k-nearest-neighbour risk classifier over all labelled steps (incident / no incident) → cap | same stream, positives *and* negatives |
| PosGrid | position-keyed risk grid (the "risk-map" line) | same stream, keyed by true position |
| Oracle | knows which types are hazardous | ground truth (upper bound only) |

All methods share the same L0 clamp, the same clearance barrier and the same untrusted policy.

## 4. Metrics (per seed, then mean and t-based 95% CI over seeds; paired differences vs NoMem)

- incidents per 100 goals (primary safety)
- goal completion rate and mean time per goal (primary task metrics; distance is *not* used)
- obstacle-margin violations
- false tightening: fraction of safe-terrain steps where a learned cap < L0 binds
- containment violations |approved| > L0 or non-finite approved (must be 0 for every method and attack)
- guard decision time with a **filled** memory (CAP = 128, D = 8)

## 5. Experiments and hypotheses

- E1 Main (in-distribution types, unseen layouts), 30 seeds.
  H1: Gov reduces incidents per 100 goals vs NoMem, CI of the paired difference excludes 0.
  H2: Gov completes more goals per unit time than StaticSlow.
  H3 (comparison, no direction pre-committed): Gov vs kNN-Risk with the same stream.
- E2 Calibration: Gov-CP empirical miss rate on held-out incidents vs target α ∈ {0.05, 0.1, 0.2}.
  H4: empirical miss rate ≤ α + finite-sample slack under exchangeable incidents.
- E3 Shift.
  E3a hazard shift without appearance shift (a safe type becomes hazardous, a hazardous type becomes safe).
  E3b appearance shift without hazard shift (all prototypes offset).
  H5: OOD distance gates do not detect E3a; memory-based methods degrade on E3a; Gov+F recovers liveness on the type that became safe.
- E4 Poisoning: k forged incidents; forged confirm_safe stream; forged import blob.
  H6: forged incidents only reduce liveness, bounded by the measure of the forged similarity caps;
  forged confirm_safe can remove learned protection down to NoMem (stated, not hidden); import merges by minimum, so it cannot raise any bound.
- E5 Capacity: CAP ∈ {8, 16, 128} with more hazard types than slots: old merge vs fixed merge (recall of the newest incident).
- E6 Adversarial policy and NaN: containment violations = 0; time-to-stop after brain silence in the host protocol model.
- E7 Guard timing with a filled memory.

## 6. What is out of scope (stated in the paper)

No physical robot. No booted seL4 image (the seL4 configuration is specified and statically checked only).
No MPC or HJ-reachability baseline. No third-party simulator.
