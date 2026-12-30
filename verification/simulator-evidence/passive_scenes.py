"""Headless passive synthetic physics checks. No robot controller or clinical task.

This tests the simulator and evidence collection, not CROS itself.
"""
import hashlib
import json
import math
import platform
import sys
import numpy as np
import mujoco

SCENES = {
    "free_fall": ("""
      <worldbody><body pos="0 0 10"><freejoint/><geom type="sphere" size="0.08" mass="1"/></body></worldbody>
    """, 0.2),
    "spring_slider": ("""
      <worldbody><body pos="0 0 2"><joint type="slide" axis="1 0 0" stiffness="4" damping="0"/>
      <geom type="sphere" size="0.05" mass="1"/></body></worldbody>
    """, 0.4),
    "passive_hinge": ("""
      <worldbody><body pos="0 0 2"><joint type="hinge" axis="0 1 0" damping="0"/>
      <geom type="capsule" fromto="0 0 0 0 0 -0.25" size="0.025" mass="1"/></body></worldbody>
    """, 0.4),
    "passive_two_link": ("""
      <worldbody><body pos="0 0 2"><joint type="hinge" axis="0 1 0" damping="0"/>
      <geom type="capsule" fromto="0 0 0 0 0 -0.25" size="0.025" mass="1"/>
      <body pos="0 0 -0.25"><joint type="hinge" axis="0 1 0" damping="0"/>
      <geom type="capsule" fromto="0 0 0 0 0 -0.2" size="0.025" mass="0.5"/>
      </body></body></worldbody>
    """, 0.4),
    "passive_ground_contact": ("""
      <worldbody><geom type="plane" size="2 2 0.1"/>
      <body pos="0 0 0.2"><freejoint/><geom type="box" size="0.05 0.05 0.05" mass="1"/></body></worldbody>
    """, 0.4),
}
DT = (0.004, 0.002, 0.001)
INITIAL = {
    "spring_slider": [0.1],
    "passive_hinge": [0.2],
    "passive_two_link": [0.2, -0.1],
}

def run(name, dt):
    body, duration = SCENES[name]
    xml = f'<mujoco model="{name}"><option timestep="{dt}" integrator="RK4" gravity="0 0 -9.81"/>{body}</mujoco>'
    model = mujoco.MjModel.from_xml_string(xml)
    data = mujoco.MjData(model)
    if name in INITIAL:
        data.qpos[:] = INITIAL[name]
    mujoco.mj_forward(model, data)
    values = []
    total = round(duration / dt)
    for _ in range(total):
        mujoco.mj_step(model, data)
        values.append([float(data.time), *map(float, data.qpos), *map(float, data.qvel)])
    array = np.asarray(values, dtype="<f8")
    if len(array) != total or not np.isfinite(array).all():
        raise RuntimeError(f"{name}: missing or non-finite observation")
    if not np.all(np.diff(array[:, 0]) > 0):
        raise RuntimeError(f"{name}: nonmonotonic sample time")
    if abs(float(array[-1, 0]) - duration) > 1e-10:
        raise RuntimeError(f"{name}: wrong horizon")
    return array, model.nq

def main():
    records = []
    for name, (_, duration) in SCENES.items():
        outputs = []
        for dt in DT:
            a, nq = run(name, dt)
            b, _ = run(name, dt)
            if a.tobytes(order="C") != b.tobytes(order="C"):
                raise RuntimeError(f"{name}/{dt}: two identical repeats differ")
            row = {
                "scene": name, "dt_s": dt, "samples": len(a), "repeat_equal": True,
                "trace_sha256": hashlib.sha256(a.tobytes(order="C")).hexdigest(),
            }
            if name == "free_fall":
                expected = 10 - 0.5 * 9.81 * duration**2
                row["analytic_abs_error_m"] = abs(float(a[-1, 3]) - expected)
            elif name == "spring_slider":
                expected = 0.1 * math.cos(2 * duration)
                row["analytic_abs_error_m"] = abs(float(a[-1, 1]) - expected)
            records.append(row)
            outputs.append(a[-1, 1:1+nq])
        # Mixed units for generalized coordinates; do not treat this as a distance.
        for i, row in enumerate(records[-len(DT):]):
            row["max_abs_final_coordinate_delta_vs_finest"] = float(np.max(np.abs(outputs[i]-outputs[-1])))
    # The analytic cases are genuine numerical reference checks with explicit limits.
    for item in records:
        if "analytic_abs_error_m" in item and item["analytic_abs_error_m"] > 1e-7:
            raise RuntimeError(f"analytic reference threshold not met: {item}")
    out = {"mujoco_version": mujoco.__version__, "numpy_version": np.__version__,
           "architecture": platform.machine(), "python": platform.python_version(),
           "scope": "synthetic passive simulator observations, not CROS or a clinical system",
           "records": records}
    print(json.dumps(out, indent=2, sort_keys=True))

if __name__ == "__main__":
    main()
