"""Validate archived numerical evidence, not the simulated physical system."""
from __future__ import annotations

import hashlib
import json
import pathlib

import numpy as np

ARRAY_KEYS = {"states", "geom_xpos", "geom_xmat"}
HASH_KEYS = {"states": "state_sha256", "geom_xpos": "position_sha256",
             "geom_xmat": "orientation_sha256"}


def digest(array):
    return hashlib.sha256(array.tobytes(order="C")).hexdigest()


def read_trace(path):
    with np.load(path, allow_pickle=False) as archive:
        if set(archive.files) != ARRAY_KEYS or len(archive.files) != len(ARRAY_KEYS):
            raise ValueError("trace keys do not match schema")
        return {key: archive[key] for key in ARRAY_KEYS}


def validate(arrays, *, samples, dt, nq, nv, ngeom, receipt=None):
    """Check layout and temporal consistency against an external manifest.

    A digest matches the supplied receipt, not an independently trusted producer.
    The shape is obtained from the archived fixture, never inferred from the trace.
    """
    if set(arrays) != ARRAY_KEYS:
        raise ValueError("trace keys do not match schema")
    if samples <= 0 or not np.isfinite(dt) or dt <= 0:
        raise ValueError("invalid expected sample count or time step")
    expected = {"states": (samples, 1 + nq + nv),
                "geom_xpos": (samples, ngeom, 3),
                "geom_xmat": (samples, ngeom, 3, 3)}
    for key, shape in expected.items():
        arr = arrays[key]
        if arr.shape != shape:
            raise ValueError(f"{key}: expected shape {shape}, got {arr.shape}")
        if arr.dtype.str != "<f8":
            raise ValueError(f"{key}: expected little-endian float64")
        if not np.isfinite(arr).all():
            raise ValueError(f"{key}: nonfinite values")
    times = arrays["states"][:, 0]
    if not np.all(np.diff(times) > 0):
        raise ValueError("timestamps not strictly increasing")
    expected_times = np.arange(1, samples + 1, dtype=np.float64) * dt
    # Allow small rounding accumulation; do not permit missing whole steps.
    tolerance = min(1e-10, dt * 1e-6)
    if not np.allclose(times, expected_times, atol=tolerance, rtol=0):
        raise ValueError("timestamps do not match expected sample grid")
    if receipt is not None:
        for key, receipt_key in HASH_KEYS.items():
            if digest(arrays[key]) != receipt[receipt_key]:
                raise ValueError(f"{key}: digest differs from archived receipt")


def audit(root):
    """Check original stage-three evidence and both recorded replicates."""
    import mujoco

    stage = root / "stage-03-aligned-geometry"
    receipt = json.loads((stage / "recording-receipt.json").read_text())
    if len(receipt) != 15:
        raise ValueError("expected 15 fixture configurations")
    validated = []
    seen = set()
    for row in receipt:
        name, dt = row["scene"], row["dt_s"]
        key = (name, dt)
        if key in seen:
            raise ValueError("duplicate receipt configuration")
        if "/" in name or name in ("", ".", ".."):
            raise ValueError("invalid fixture name")
        seen.add(key)
        tag = f"{dt:.3f}".replace(".", "p")
        folder = stage / name
        model = mujoco.MjModel.from_xml_path(str(folder / f"scene-{tag}.xml"))
        if model.opt.timestep != dt:
            raise ValueError("fixture and receipt time steps differ")
        params = dict(samples=row["samples"], dt=dt, nq=model.nq,
                      nv=model.nv, ngeom=model.ngeom, receipt=row)
        for replicate in (1, 2):
            validate(read_trace(folder / f"trace-{tag}-run{replicate}.npz"), **params)
        validated.append({"scene": name, "dt_s": dt, "samples": row["samples"],
                          "validated_replicates": 2})
    expected = {(name, dt) for name in ("free_fall", "spring_slider", "passive_hinge",
                "passive_two_link", "passive_ground_contact") for dt in (0.004, 0.002, 0.001)}
    if seen != expected:
        raise ValueError("fixture coverage differs from expected stage")
    return validated


if __name__ == "__main__":
    import sys
    print(json.dumps({"validated": audit(pathlib.Path(sys.argv[1]))},
                     indent=2, sort_keys=True))
