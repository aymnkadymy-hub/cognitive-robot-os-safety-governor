"""Independently compare recorded geometry with a fresh forward evaluation."""
import json
import pathlib
import sys
import mujoco
import numpy as np

root = pathlib.Path(sys.argv[1])
records = []
for stage in ("stage-02-recorded-scenes", "stage-03-aligned-geometry"):
    for scene in sorted((root / stage).iterdir()):
        if not scene.is_dir():
            continue
        max_position = max_rotation = 0.0
        for xml in sorted(scene.glob("scene-*.xml")):
            tag = xml.stem.removeprefix("scene-")
            model = mujoco.MjModel.from_xml_path(str(xml))
            fresh = mujoco.MjData(model)
            for replicate in (1, 2):
                with np.load(scene / f"trace-{tag}-run{replicate}.npz") as trace:
                    for state, pos, mat in zip(trace["states"], trace["geom_xpos"], trace["geom_xmat"]):
                        fresh.time = state[0]
                        fresh.qpos[:] = state[1:1+model.nq]
                        fresh.qvel[:] = state[1+model.nq:]
                        mujoco.mj_forward(model, fresh)
                        max_position = max(max_position, float(np.max(np.abs(pos-fresh.geom_xpos))))
                        max_rotation = max(max_rotation, float(np.max(np.abs(mat-fresh.geom_xmat.reshape(model.ngeom,3,3)))))
        records.append({"stage":stage,"scene":scene.name,"max_position_delta_m":max_position,
                        "max_rotation_matrix_element_delta":max_rotation})
        if stage == "stage-03-aligned-geometry" and (max_position > 1e-12 or max_rotation > 1e-12):
            raise RuntimeError("aligned stage failed")
print(json.dumps(records, indent=2, sort_keys=True))
