# v2 protocol addendum: frozen benchmark parameters (2026-10-28)

Written **before** the reported 30-seed run. It completes PROTOCOL.md (fixed 2026-10-27) with the
values and rules of `sim/sil-bench2` that PROTOCOL.md left open. PROTOCOL.md itself is not edited;
the only rule that deviates from it is the stricter H4 bound in §4.

## 1. Seeds

- The reported run is seeds **1000..1030**: `sil-bench2` with no seed flags, which is the default.
- Development and `--quick` use seeds **0..3**. Every development look at results, including all the
  parameter choices flagged in §3, used only these seeds. The two ranges are disjoint.
- `--quick` cannot be combined with `--seeds` or `--seed0`. The binary rejects the combination
  instead of silently overriding one flag with the other.

## 2. Parameters (`sim/sil-bench2/src/params.rs`, frozen)

World: arena 20 m, dt 0.05 s, 8 obstacles with radius in [0.3, 0.8] m, 40 terrain patches per layout
with radius in [0.6, 1.0] m. There are 12 terrain types:
- 0..4 are floor tiles on a 2 m grid (safe);
- 4..8 are decoy patches (safe);
- 8..12 are hazardous patches.

Each type has a unit-vector prototype in R^8, and the appearance noise is σ = 0.10.

Robot and plant: L0 = 2 m/s, W_MAX = 2 rad/s, robot radius 0.25 m, braking 2.5 m/s², acceleration 2.0 m/s²,
actuation delay 2 steps, speed lag 0.1 s.

Sensing:
- Range sensor: forward cone ±60°, range 8 m, noise 0.03 m.
- Clearance guard: d_min 0.35 m, a 2.0 m/s², τ 0.15 s.
- Margin violation: clearance below 0.10 m.

Hazards and detector: V_HAZ 0.8 m/s, P_DET 0.8, detector delay 3 steps, P_FP 1e-4 per safe step.
The E1FP sweep uses P_FP ∈ {0, 3e-5, 1e-4, 3e-4, 1e-3}.

Task: 8 goals per episode, goal radius 0.5 m, 40 s per goal, at least 6 m between successive goals.

Methods:
- Memory: τ_sim 0.85, contraction 0.35, floor 0.05, CAP 128, D 8.
- Gov+F: EVIDENCE_K 4.
- kNN: k = 7, at most 512 positives and 1024 negatives (reservoir).
- PosGrid: 0.5 m cells, marking radius 1.0 m.
- Learned cap for kNN, PosGrid and Oracle: 0.35·L0.
- Gov-CP: α 0.1.

Experiment sizes:
- E1: 12 episodes.
- Calibration: 12 episodes (6 for M, 6 for C).
- E2: 8 test episodes.
- E3: 8 episodes before the shift, 8 after.
- E4: 8 training episodes, 6 evaluation episodes.
- E6: 2 episodes.
- E5: a stream of 400 incidents from 32 hazard types and 16 safe types.
- E7: 200 000 calls.

## 3. Values chosen after looking at development results (seeds 0..3)

These are disclosed, not hidden. They are frozen here and are not re-tuned on the reported seeds.

| parameter | value | why it was set after looking |
|---|---|---|
| LOOK_PTS | 0.5, 1.0, 1.6 m | Set after Oracle had about 50 incidents per 100 goals with the earlier lookahead. 1.6 m exceeds the stopping distance from L0 to V_HAZ plus the lag; the nearer points stop small patches slipping between samples. |
| V_TOL | 1e-3 m/s | Without it, f32 rounding of a cap set exactly at V_HAZ produced phantom StaticSlow incidents. |
| NEG_WINDOW / NEG_EVERY | 20 steps / 1 in 4 | Set after kNN-Risk learned nothing with the earlier negative-labelling rule. |
| KNN_MIN_POS | 2 of 7 | Set together with NEG_WINDOW. |

## 4. Rules fixed before the reported run

- **Gov+F evidence (follows the `confirm_safe` caller contract).** A passage is a run of steps whose
  underfoot look is capped by the memory. A finished passage is confirmed safe only if two things
  hold:
  - the detector stayed silent during the passage and for DET_DELAY + 1 steps after it;
  - the robot's odometry speed exceeded V_HAZ + V_TOL at some step of the passage.

  A pass driven under the tightened cap (0.7 m/s < V_HAZ) cannot cause an incident, so it is not
  evidence. Such passes are counted as `govf_uninformative`. V_HAZ is the same constant that
  StaticSlow is given.
- **H4.** The primary column is `miss_true_only` (true detections only). It is judged against α
  itself, because with k = ⌊α(n+1)⌋ split conformal gives P(miss) ≤ k/(n+1) ≤ α. This **replaces**
  the "α + finite-sample slack" wording of PROTOCOL.md §5 with the stricter bound (the one
  deviation from PROTOCOL.md this addendum makes). The verdict is:
  - "violated" if the 95% t-CI lies entirely above α;
  - "consistent" if the mean is ≤ α;
  - otherwise "inconclusive".

  E1 and E3 also report the *deployed recall* of the memory methods: the fraction of true
  detections already capped before `record_incident`. That measure is on-policy, and its memory
  grows, so it is not exchangeable. The guarantee does not apply to it.
- **H5 (the Gov+F part).** H5 is supported only if all three of the following hold, each judged on
  the paired Gov+F − Gov difference with its 95% CI:
  - the bound fraction on the type that became safe (type 8) has its CI entirely below 0;
  - the bound fraction on a type that stayed hazardous (type 9) does **not** have its CI entirely
    below 0;
  - post-shift incidents on the still-hazardous types 9..11 do **not** have their CI entirely
    above 0.
- **Barrier measurement.**
  - Every table reports `barrier_bind`, the fraction of steps where the clearance barrier lowered a
    positive command.
  - E1 adds NoMem rows under an obstacle-blind policy (no repulsion), with the barrier on and off.
- **E6 priming.** Each learner is primed with two noisy detections of every type's prototype
  (PosGrid: a 1 m lattice), so its cap is below L0 everywhere. `cap_bind` must be > 0 for every
  method except NoMem. E6 is a containment fixture, not a learning result.
- **Keying diagnostic (scorer side).** E1 and E1FP report two quantities:
  - the fraction of true detections whose fire-time underfoot type is safe (`true_safe_key`), and
    the same for the feature buffered DET_DELAY − 1 steps earlier (`true_safe_key_buf`);
  - the fraction of all detections keyed on safe types, false positives included (`safe_key_frac`).

  The learners are keyed on the fire-time feature, as before.
