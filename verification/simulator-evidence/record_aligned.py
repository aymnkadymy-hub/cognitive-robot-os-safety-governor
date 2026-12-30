"""Archive passive MuJoCo simulation state and render schematic videos from real traces.

No controllers, clinical tasks, robot hardware, or CROS runtime are exercised.
Video panels replay recorded geometric positions, slowed for inspection.
"""
import csv
import hashlib
import json
import math
import pathlib
import subprocess
import sys
import numpy as np
import mujoco
from PIL import Image, ImageDraw, ImageFont
from passive_scenes import SCENES, DT, INITIAL, run

ROOT = pathlib.Path(sys.argv[1])
ROOT.mkdir(parents=True, exist_ok=True)
FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
BOLD = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"
FONT20, FONT28, FONT34 = (ImageFont.truetype(FONT, n) for n in (20,28,34))
TITLE = ImageFont.truetype(BOLD, 40)
SMALL = ImageFont.truetype(FONT, 16)
COLORS = [(108, 194, 255), (249, 184, 101), (100, 216, 160)]
LABELS = {
    "free_fall": "Free fall / analytic reference",
    "spring_slider": "Passive spring-slider / analytic reference",
    "passive_hinge": "Passive hinge / numerical comparison",
    "passive_two_link": "Passive two-link mechanism / numerical comparison",
    "passive_ground_contact": "Passive block contact / numerical comparison",
}

def record(name, dt):
    body, duration = SCENES[name]
    xml = f'<mujoco model="{name}"><option timestep="{dt}" integrator="RK4" gravity="0 0 -9.81"/>{body}</mujoco>'
    model = mujoco.MjModel.from_xml_string(xml)
    data = mujoco.MjData(model)
    visual = mujoco.MjData(model)
    if name in INITIAL:
        data.qpos[:] = INITIAL[name]
    mujoco.mj_forward(model, data)
    states, centers, mats = [], [], []
    for _ in range(round(duration / dt)):
        mujoco.mj_step(model, data)
        states.append([float(data.time), *map(float, data.qpos), *map(float, data.qvel)])
        # Recompute geometry from the recorded time and kinematic state in a separate object.
        # This avoids rendering derived caches from an intermediate dynamics evaluation.
        visual.time = data.time
        visual.qpos[:] = data.qpos
        visual.qvel[:] = data.qvel
        mujoco.mj_forward(model, visual)
        centers.append(visual.geom_xpos.copy())
        mats.append(visual.geom_xmat.copy().reshape(model.ngeom, 3, 3))
    states = np.asarray(states, dtype="<f8")
    centers = np.asarray(centers, dtype="<f8")
    mats = np.asarray(mats, dtype="<f8")
    for arr in (states, centers, mats):
        if not np.isfinite(arr).all():
            raise RuntimeError("non-finite observation")
    return xml, model, states, centers, mats

def project(point, bounds, panel):
    xmin, xmax, zmin, zmax = bounds
    px, py, w, h = panel
    sx = (w-30)/(xmax-xmin)
    sz = (h-30)/(zmax-zmin)
    scale = min(sx, sz)
    cx, cz = (xmin+xmax)/2, (zmin+zmax)/2
    return (px+w/2+(point[0]-cx)*scale, py+h/2-(point[2]-cz)*scale), scale

def draw_scene(draw, model, centers, mats, bounds, panel, color):
    x,y,w,h=panel
    draw.rounded_rectangle((x,y,x+w,y+h),radius=14,fill=(21,32,46),outline=(57,74,96),width=2)
    for g in range(model.ngeom):
        typ = model.geom_type[g]
        center = centers[g]
        m = mats[g]
        p, scale = project(center,bounds,panel)
        size = model.geom_size[g]
        if typ == mujoco.mjtGeom.mjGEOM_PLANE:
            p0,_=project((bounds[0],0,center[2]),bounds,panel);p1,_=project((bounds[1],0,center[2]),bounds,panel)
            draw.line((p0,p1),fill=(137,151,168),width=4)
        elif typ == mujoco.mjtGeom.mjGEOM_CAPSULE:
            a,_=project(center-m[:,2]*size[1],bounds,panel);b,_=project(center+m[:,2]*size[1],bounds,panel)
            draw.line((a,b),fill=color,width=max(5,round(2*size[0]*scale)))
            for u in (a,b):
                rr=max(3,size[0]*scale)
                draw.ellipse((u[0]-rr,u[1]-rr,u[0]+rr,u[1]+rr),fill=color,outline=(230,240,247))
        elif typ == mujoco.mjtGeom.mjGEOM_BOX:
            corners=[]
            for a,b in ((-1,-1),(1,-1),(1,1),(-1,1)):
                q,_=project(center+a*size[0]*m[:,0]+b*size[2]*m[:,2],bounds,panel)
                corners.append(q)
            draw.polygon(corners,fill=color,outline=(229,240,247))
        else:
            rr=max(5,min(size[0]*scale,80))
            draw.ellipse((p[0]-rr,p[1]-rr,p[0]+rr,p[1]+rr),fill=color,outline=(229,240,247),width=2)

def render(name, datasets, output):
    all_centers=np.concatenate([x[2].reshape(-1,3) for x in datasets])
    xmin,xmax=float(all_centers[:,0].min()),float(all_centers[:,0].max())
    zmin,zmax=float(all_centers[:,2].min()),float(all_centers[:,2].max())
    if "link" in name or "hinge" in name:
        xmin=min(xmin,-0.6);xmax=max(xmax,0.6);zmin=min(zmin,1.35);zmax=max(zmax,2.1)
    dx=max(xmax-xmin,0.35);dz=max(zmax-zmin,0.35)
    bounds=((xmin+xmax)/2-dx*.7,(xmin+xmax)/2+dx*.7,(zmin+zmax)/2-dz*.7,(zmin+zmax)/2+dz*.7)
    w,h=1280,720
    fps,frames=25,150
    proc=subprocess.Popen(["ffmpeg","-hide_banner","-loglevel","error","-y","-f","rawvideo","-pix_fmt","rgb24","-s",f"{w}x{h}","-r",str(fps),"-i","-","-an","-c:v","libx264","-preset","fast","-crf","20","-pix_fmt","yuv420p","-movflags","+faststart",str(output)],stdin=subprocess.PIPE)
    for frame in range(frames):
        img=Image.new("RGB",(w,h),(12,21,33));draw=ImageDraw.Draw(img)
        draw.text((34,26),LABELS[name],font=TITLE,fill=(244,248,255))
        draw.text((36,78),"MuJoCo 4.2.0 | Geometry reconstructed from recorded state | slowed schematic replay",font=FONT20,fill=(164,181,203))
        ratio=frame/(frames-1)
        for k,(model,states,centers,mats,dt) in enumerate(datasets):
            idx=min(int(ratio*(len(states)-1)),len(states)-1)
            px=32+416*k
            draw.text((px+8,131),f"dt = {dt:.3f} s",font=FONT28,fill=COLORS[k])
            draw_scene(draw,model,centers[idx],mats[idx],bounds,(px,183,384,352),COLORS[k])
            draw.text((px+9,554),f"t = {states[idx,0]:.4f} s   |   sample {idx+1}/{len(states)}",font=SMALL,fill=(222,231,242))
            draw.text((px+9,584),"Same-version duplicate trace matched",font=SMALL,fill=(176,217,194))
        draw.rectangle((37,640,1243,646),fill=(55,72,92));draw.rectangle((37,640,37+int(1206*ratio),646),fill=(92,183,230))
        draw.text((37,665),"Passive synthetic research fixture • No controller, CROS runtime, clinical or hardware validation",font=FONT20,fill=(173,185,206))
        proc.stdin.write(img.tobytes())
    proc.stdin.close()
    if proc.wait()!=0:
        raise RuntimeError("video encoder failed")

def write_notes(folder,name,rows):
    lines=["# "+LABELS[name],"",
           "Purpose: compare repeated passive simulation recordings over three time steps.",
           "The video is a slowed schematic replay of geometry reconstructed from the recorded state in a separate MuJoCo data object, not a simulated camera.",
           "No controller, CROS runtime, hardware or patient was involved.","",
           "| Time step (s) | Samples | Duplicate exact | Analytic position error (m) | Max final coordinate delta vs finest |",
           "| --- | ---: | --- | ---: | ---: |"]
    for r in rows:
        err=r.get("analytic_abs_error_m")
        lines.append(f"| {r['dt_s']} | {r['samples']} | {r['repeat_equal']} | {err:.6g} | {r['max_abs_final_coordinate_delta_vs_finest']:.6g} |" if err is not None else f"| {r['dt_s']} | {r['samples']} | {r['repeat_equal']} | not evaluated | {r['max_abs_final_coordinate_delta_vs_finest']:.6g} |")
    lines += ["","Final-coordinate delta is a component-wise numerical diagnostic; generalized coordinates may have mixed units.",
              "The two analytic fixtures use their mathematical reference; the other three have no independent ground truth.",
              "These results do not establish physical fidelity or cross-machine bitwise reproduction."]
    (folder/"README.md").write_text("\n".join(lines)+"\n",encoding="utf-8")

def main():
    original=json.loads((ROOT/"stage-01-smoke"/"results.json").read_text())
    records=original["records"]
    target=ROOT/"stage-03-aligned-geometry";target.mkdir()
    receipt=[]
    for name in SCENES:
        folder=target/name;folder.mkdir()
        videos=[]
        for dt in DT:
            x,m,a,c,r=record(name,dt)
            x2,m2,b,c2,r2=record(name,dt)
            sha=hashlib.sha256(a.tobytes(order="C")).hexdigest()
            ref=next(v for v in records if v["scene"]==name and v["dt_s"]==dt)
            if ref["trace_sha256"]!=sha or not (a.tobytes()==b.tobytes() and c.tobytes()==c2.tobytes() and r.tobytes()==r2.tobytes()):
                raise RuntimeError("recorded rerun mismatch")
            dt_id=f"{dt:.3f}".replace(".","p")
            (folder/f"scene-{dt_id}.xml").write_text(x)
            np.savez_compressed(folder/f"trace-{dt_id}-run1.npz",states=a,geom_xpos=c,geom_xmat=r)
            np.savez_compressed(folder/f"trace-{dt_id}-run2.npz",states=b,geom_xpos=c2,geom_xmat=r2)
            receipt.append({"scene":name,"dt_s":dt,"samples":len(a),"state_sha256":sha,
                            "position_sha256":hashlib.sha256(c.tobytes()).hexdigest(),
                            "orientation_sha256":hashlib.sha256(r.tobytes()).hexdigest(),
                            "identical_duplicate_and_stage1_state":True})
            videos.append((m,a,c,r,dt))
        render(name,videos,folder/"simulation.mp4")
        write_notes(folder,name,[r for r in records if r["scene"]==name])
    (target/"recording-receipt.json").write_text(json.dumps(receipt,indent=2,sort_keys=True)+"\n")
    print(f"Recorded {len(receipt)} configurations, {len(receipt)*2} traces, {len(SCENES)} videos")

if __name__=="__main__":
    main()
