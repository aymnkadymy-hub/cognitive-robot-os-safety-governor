# training/ — host-side RL training (optional; provided for transparency)

**You do not need anything in this directory to reproduce any safety result.** The trained
weights are already committed inside the policy crates under `policies/*-policy/src/`. See
[`docs/ENVIRONMENT.md`](../docs/ENVIRONMENT.md) §4.

## Scripts

| Script | Produces |
|---|---|
| `train_cartpole.py` | `policies/cartpole-policy/src/weights.rs` |
| `train_mujoco_pendulum.py` | `policies/mujoco-pendulum-policy/src/weights.rs` |
| `train_walker.py` | `policies/walker-policy/src/weights.rs` |
| `train_humanoid.py` | `policies/humanoid-policy/src/weights.bin` (+ `ref_samples.bin`) |
| `train_car.py` | `car_ppo.zip` (PPO checkpoint, see below) |
| `export_car_policy.py` | `policies/nav-policy/src/weights.rs` exported from `car_ppo.zip` |

Training uses Python (PyTorch / Stable-Baselines3-style PPO/SAC); environments live under
[`tools/host-sim/`](../tools/host-sim/) (`car_env.py`, `minecraft_env.py`, MuJoCo XMLs).

## Provenance of the committed checkpoint `car_ppo.zip`

`car_ppo.zip` is a Stable-Baselines3 PPO checkpoint for the car environment
(`tools/host-sim/car_env.py`), produced by `train_car.py` (which resumes from this file when present and
overwrites it each round). It is committed so that `export_car_policy.py` and the live viewer
(`tools/host-sim/car_rl_watch.py`) work without retraining. Evaluation inside `train_car.py` uses fixed
seeds (`seed0=9000`, episodes paired across governed/ungoverned runs); the *safety* results in
the paper do not depend on this checkpoint's exact weights — the governor treats every policy
as an untrusted black box.
