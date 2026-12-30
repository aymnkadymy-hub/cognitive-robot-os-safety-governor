# Passive simulator evidence

Independent research fixtures for assessing simulator observations and experiment records. These checks do not run the Cognitive Robot OS implementation or any controller, medical procedure, physical robot or hardware. No safety or clinical-readiness claim follows from them.

## Initial experiment

On 30 December 2026, MuJoCo Core 4.2.0, NumPy 2.3.5, Python 3.12.16, Linux x86-64, CPU-only headless execution. Five passive physical fixtures, three temporal resolutions (4, 2, 1 ms), two executions per configuration. All 15 same-host pairs had exactly equal recorded state bytes. Two fixtures had analytic references; the others had only numerical comparison against the finest sampled timestep.

| Fixture | Independent reference | Observed maximum absolute final analytic error |
| --- | --- | --- |
| Free fall | Closed-form position for this fixture | 2.49e-14 m |
| Spring slider | Closed-form undamped oscillator position | 1.95e-12 m |
| Passive hinge | No independent reference in this run | Not evaluated |
| Passive two-link | No independent reference in this run | Not evaluated |
| Passive ground contact | No independent reference in this run | Not evaluated |

See [the recorded results](results.json). The final-coordinate delta is a diagnostic, not a physical distance for mixed generalized coordinates. Agreement across repeated runs or smaller timesteps does not establish physical fidelity.

## Before and after: observation geometry

The original recording procedure preserved the state and copied the derived geometry fields after each simulation step. A separate forward-evaluation audit detected geometry/state alignment differences. The revised procedure reconstructs geometry from the recorded state in a separate MuJoCo data object without modifying the original simulated state.

| Fixture | Largest position difference before (m) | After (m) |
| --- | ---: | ---: |
| Free fall | 0 | 0 |
| Spring slider | 3.025e-9 | 0 |
| Passive hinge | 5.355e-8 | 0 |
| Passive two-link | 7.791e-8 | 0 |
| Ground contact | 1.368e-4 | 0 |

[Audit results](geometry-alignment-before-after.json) also report element-wise rotation matrix differences. All re-recorded state hashes still matched the initial experiment; the corrected geometry audit reproduced zero difference for the recorded fixtures. This is an observation/replay consistency correction, not a physics-engine or control-system fix.

## Reproduce the software-only checks

Use a separate environment with the official MuJoCo Core package, version 4.2.0, and NumPy 2.3.5. Optional recording requires Pillow, FFmpeg with libx264, and DejaVu Sans fonts. Do not use the main application's environment for these research dependencies.

From the repository root, use a fresh output directory:

```sh
out=$(mktemp -d)
mkdir "$out/stage-01-smoke"
python3 verification/simulator-evidence/passive_scenes.py > "$out/stage-01-smoke/results.json"
python3 verification/simulator-evidence/record_scenes.py "$out"
python3 verification/simulator-evidence/record_aligned.py "$out"
python3 verification/simulator-evidence/check_geometry_alignment.py "$out" > "$out/geometry-alignment-before-after.json"
```

The two recorders create separate folders and preserve both stages. The videos replay recorded geometry schematically at a slowed rate, not simulated camera footage. They do not themselves prove that the numerical observations are accurate.

## Stage 04: recording-integrity checks

A second audit exposed an incompleteness in the earlier geometry comparison: iterating with `zip`
can silently truncate unequal arrays, and a NaN can be ignored by the running maximum. The earlier
geometry comparison remains preserved as historical evidence.

The [new archive validator](audit_recordings.py) checks the declared array layout, float type,
finite values, expected sample grid and data hashes against the prior recording receipt. It checked
all 30 original corrected-stage traces. A [negative-control experiment](negative_controls.py)
mutated copies of one passive fixture. Of 12 deliberately invalid copies, the old check accepted
nine; the strict validator accepted none. The untouched reference passed both. See the
[before/after results](recording-integrity-results.json) for each case and its rejection reason.

After the recording commands above, reproduce the archive-level audit with:

```sh
python3 -B verification/simulator-evidence/audit_recordings.py "$out"
python3 -B verification/simulator-evidence/negative_controls.py "$out" "$out/stage-04-negative-fixtures"
```

Use a new negative-fixture output directory. This stage checks archived evidence, not motion,
so it does not create a new video. The complete original recordings and negative copies are
preserved separately; they are not committed here. Hashes establish correspondence with the
supplied receipt, not independent authenticity or physical validity. The checked mutations
are examples, not proof that all possible corruptions are detectable. The archive-level
audit was run separately from the CI smoke job, which does not create videos or raw archives.

## Further research

Actual Codex CLI and Claude Code Opus 4.6 text-only reviews independently suggested broader reference checks, explicit sample schemas, independent negative controls and comparisons across simulator versions and environments. Astra reviewed the public documentation of MuJoCo, Gazebo, robosuite, dVRK simulation, SOFA and CRESSim. No model performed simulator execution; the experiment and audit were executed separately in the cloud.

Primary public references: [MuJoCo](https://github.com/google-deepmind/mujoco), [MuJoCo computation documentation](https://mujoco.readthedocs.io/en/stable/computation/), [Gazebo](https://github.com/gazebosim/gz-sim), [robosuite](https://github.com/ARISE-Initiative/robosuite), [dVRK simulator limitations](https://dvrk.readthedocs.io/main/pages/software/simulators.html), [SOFA](https://github.com/sofa-framework/sofa), [CRESSim](https://tbs-ualberta.github.io/CRESSim/). Other engines and clinical-context research environments have not been executed here. Treat proposed validation criteria as hypotheses until independently tested. Keep existing experiment artifacts unchanged, and distinguish new simulator checks from conclusions about the system.
