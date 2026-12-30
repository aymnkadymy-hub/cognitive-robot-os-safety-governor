"""Compare a previous geometry-only audit with strict evidence validation.

Only copied synthetic archived arrays are mutated. Originals are never changed.
"""
from __future__ import annotations

import json
import pathlib
import sys

import mujoco
import numpy as np

from audit_recordings import audit, read_trace, validate


def previous_audit(arrays, model):
    """Reproduce the old loop's comparison behavior on one synthetic fixture."""
    fresh = mujoco.MjData(model)
    max_position = max_rotation = 0.0
    for state, pos, mat in zip(arrays["states"], arrays["geom_xpos"], arrays["geom_xmat"]):
        fresh.time = state[0]
        fresh.qpos[:] = state[1:1+model.nq]
        fresh.qvel[:] = state[1+model.nq:]
        mujoco.mj_forward(model, fresh)
        max_position = max(max_position, float(np.max(np.abs(pos-fresh.geom_xpos))))
        max_rotation = max(max_rotation, float(np.max(np.abs(mat-fresh.geom_xmat.reshape(model.ngeom,3,3)))))
    return max_position <= 1e-12 and max_rotation <= 1e-12


def main(root, out):
    baseline = audit(root)
    stage = root / "stage-03-aligned-geometry"
    receipt = json.loads((stage / "recording-receipt.json").read_text())[0]
    folder = stage / receipt["scene"]
    tag = f"{receipt['dt_s']:.3f}".replace(".", "p")
    model = mujoco.MjModel.from_xml_path(str(folder / f"scene-{tag}.xml"))
    reference = read_trace(folder / f"trace-{tag}-run1.npz")
    kwargs = dict(samples=receipt["samples"], dt=receipt["dt_s"], nq=model.nq,
                  nv=model.nv, ngeom=model.ngeom, receipt=receipt)
    cases = {}
    def copy():
        return {k: v.copy() for k, v in reference.items()}
    cases["original"] = copy()
    cases["truncated_geometry"] = copy()
    cases["truncated_geometry"]["geom_xpos"] = reference["geom_xpos"][:-1].copy()
    cases["all_arrays_truncated"] = {k: v[:-1].copy() for k, v in reference.items()}
    cases["empty_trace"] = {k: v[:0].copy() for k, v in reference.items()}
    cases["position_nan"] = copy()
    cases["position_nan"]["geom_xpos"][0, 0, 0] = np.nan
    cases["rotation_infinity"] = copy()
    cases["rotation_infinity"]["geom_xmat"][0, 0, 0, 0] = np.inf
    cases["duplicate_sample"] = copy()
    for arr in cases["duplicate_sample"].values():
        arr[1] = arr[0]
    cases["wrong_order"] = {k: v[::-1].copy() for k, v in reference.items()}
    cases["wrong_time_units"] = copy()
    cases["wrong_time_units"]["states"][:, 0] *= 1000
    cases["position_change"] = copy()
    cases["position_change"]["geom_xpos"][0, 0, 0] += 0.001
    cases["wrong_dtype"] = copy()
    cases["wrong_dtype"]["geom_xpos"] = reference["geom_xpos"].astype("<f4")
    cases["extra_array"] = copy()
    cases["extra_array"]["extra"] = np.zeros((1,))
    cases["subtolerance_change"] = copy()
    cases["subtolerance_change"]["geom_xpos"][0, 0, 0] += 1e-14

    outcomes = []
    out.mkdir()
    for name, arrays in cases.items():
        np.savez_compressed(out / f"{name}.npz", **arrays)
        try:
            old_pass = previous_audit(arrays, model)
            old_detail = None
        except (ValueError, IndexError) as exc:
            old_pass, old_detail = False, str(exc)
        try:
            validate(arrays, **kwargs)
            new_pass, new_detail = True, None
        except ValueError as exc:
            new_pass, new_detail = False, str(exc)
        expected_pass = name == "original"
        if new_pass != expected_pass:
            raise RuntimeError(f"unexpected result: {name}")
        outcomes.append({"case": name, "previous_pass": old_pass, "strict_pass": new_pass,
                         "expected_pass": expected_pass, "previous_error": old_detail,
                         "strict_error": new_detail})
    report = {"reference_scene": receipt["scene"], "configurations": len(baseline),
              "original_replicates_validated": sum(r["validated_replicates"] for r in baseline),
              "negative_controls": len(cases)-1,
              "previous_false_accepts": sum(r["previous_pass"] and not r["expected_pass"] for r in outcomes),
              "strict_false_accepts": sum(r["strict_pass"] and not r["expected_pass"] for r in outcomes),
              "cases": outcomes, "original_records": baseline,
              "mujoco": mujoco.__version__, "numpy": np.__version__}
    print(json.dumps(report, indent=2, sort_keys=True))


if __name__ == "__main__":
    main(pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]))
