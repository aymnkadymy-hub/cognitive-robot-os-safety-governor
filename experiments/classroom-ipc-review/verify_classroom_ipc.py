#!/usr/bin/env python3
"""Classroom-only serial evidence accounting; no control payloads or hardware."""
import argparse, hashlib, json, re, sys
from pathlib import Path
CYCLES=300
PREFIX="[classroom-ipc]"
EVENT=re.compile(r"^\[classroom-ipc\] (body|brain|guard) (send|recv) ([0-9]+) ([0-9]+)$")
DONE=re.compile(r"^\[classroom-ipc\] done ([0-9]+)$")
EXPECTED_PER_CYCLE=(("body","send",0),("brain","recv",0),("brain","send",1),("guard","recv",0),("guard","send",1),("body","recv",1))
SUMMARY=re.compile(r"^\[body\] cycles=(\d+) .*")
BAD=re.compile(r"\bfault\b|\bpanic\b|assertion failed|unhandled exception", re.I)
MARKERS=("Booting all finished, dropped to user space","[guard] spinal-cord online","[brain] cognitive PD online","[body] MuJoCo-twin physics PD online","[body] starting closed loop:","[body] ===== closed-loop result =====")
def sha(data):return hashlib.sha256(data).hexdigest()
def assess(raw, baseline=None, exit_code=None):
    lines=raw.decode("utf-8",errors="replace").splitlines()
    events=[]; done=[]; errors=[]
    for i,line in enumerate(lines):
        if PREFIX not in line: continue
        m=EVENT.fullmatch(line)
        if m:
            role,kind,cycle,ch=m.groups()
            events.append((role,kind,int(cycle),int(ch),i))
        else:
            m=DONE.fullmatch(line)
            if m: done.append((int(m.group(1)),i))
            else: errors.append(f"malformed/incomplete evidence marker at line {i+1}")
    expected=[(a,b,cycle,d) for cycle in range(CYCLES) for a,b,d in EXPECTED_PER_CYCLE]
    actual=[r[:4] for r in events]
    if actual!=expected:
        idx=next((i for i,(x,y) in enumerate(zip(actual,expected)) if x!=y),min(len(actual),len(expected)))
        errors.append(f"ordered event stream mismatch at index {idx}: expected={expected[idx:idx+1]}, actual={actual[idx:idx+1]}; expected {len(expected)}, got {len(actual)}")
    if len(done)!=1 or done[0][0]!=CYCLES or (events and done[0][1]<=events[-1][4]):errors.append("missing, duplicate, premature or incorrect completion")
    positions={m:[i for i,x in enumerate(lines) if x.startswith(m)] for m in MARKERS}
    if not all(len(x)==1 for x in positions.values()):
        errors.append("missing/duplicate application lifecycle marker")
    elif events and len(done)==1:
        boot,guard,brain,body,start,finish=[positions[m][0] for m in MARKERS]
        if not boot<min(guard,brain,body)<max(guard,brain,body)<finish:errors.append("invalid startup order")
        if not body<start<events[0][4] or not done[0][1]<finish:errors.append("loop/start/finish ordering mismatch")
    summaries=[(i, int(m.group(1))) for i,x in enumerate(lines) if (m:=SUMMARY.fullmatch(x))]
    outcomes=[i for i,x in enumerate(lines) if x.startswith(("[body] PASS:","[body] pole fell."))]
    if len(summaries)!=1 or summaries[0][1]!=CYCLES or len(outcomes)!=1 or (len(done)==1 and not done[0][1]<summaries[0][0]<outcomes[0]):
        errors.append("final application summary missing, contradictory or outside completion")
    if BAD.search(raw.decode(errors="replace")):errors.append("fault marker present")
    if exit_code not in (0,124):errors.append("unexpected or missing process exit")
    # Compare original application serial lines; no boot-loader addresses are expected to be identical.
    baseline_match=None
    if baseline is not None:
        def application(data):
            return [x for x in data.decode(errors="replace").splitlines() if x.startswith(("[guard]","[brain]","[body]","[view]"))]
        baseline_match=application(raw)==application(baseline)
        if not baseline_match:errors.append("original application report differs from uninstrumented baseline")
    return {"scope":"classroom QEMU opaque lifecycle only; send markers are attempted notifications; no control-value proof",
            "accepted":not errors,"event_count":len(events),"expected_event_count":len(expected),"completed_cycles":done[0][0] if len(done)==1 else None,
            "counts":{f"{r}_{k}":sum(x[:2]==(r,k) for x in events) for r in ("body","brain","guard") for k in ("send","recv")},
            "baseline_application_lines_identical":baseline_match,"exit_code":exit_code,"raw_sha256":sha(raw),"errors":errors}
def synthetic_selftest(baseline):
    lines=baseline.decode(errors="replace").splitlines()
    # Preserve baseline report exactly. Insert synthetic markers only for checker testing.
    where=next(i for i,x in enumerate(lines) if x.startswith("[body] starting closed loop:"))+1
    # Boot may print brain startup after first send. Put it before test markers, allowing same reported order.
    where=max(where,next(i for i,x in enumerate(lines) if x.startswith("[brain] cognitive PD online"))+1)
    finish=next(i for i,x in enumerate(lines) if x.startswith("[body] ===== closed-loop result ====="))
    payload=[f"{PREFIX} {r} {k} {c} {ch}" for c in range(CYCLES) for r,k,ch in EXPECTED_PER_CYCLE]
    good=lines[:where]+payload+lines[where:finish]+[f"{PREFIX} done {CYCLES}"]+lines[finish:]
    raw=lambda a: ("\n".join(a)+"\n").encode()
    controls={"positive_fixture":good,
              "missing_receive":good[:where+1]+good[where+2:],
              "duplicate_receive":good[:where+2]+[good[where+1]]+good[where+2:],
              "wrong_channel":good[:where+1]+[f"{PREFIX} brain recv 0 1"]+good[where+2:],
              "wrong_cycle":good[:where+1]+[f"{PREFIX} brain recv 1 0"]+good[where+2:],
              "out_of_order":good[:where]+[good[where+1],good[where]]+good[where+2:],
              "truncated":good[:where+100],
              "extra_event_after_done":good+[f"{PREFIX} body send 300 0"],
              "malformed_marker":good[:where]+[f"{PREFIX} body send"]+good[where+1:],
              "contradictory_summary":[x.replace("cycles=300","cycles=299") if x.startswith("[body] cycles=") else x for x in good],
              "changed_original_report":[x.replace("x=0/1000","x=1/1000") if x.startswith("[view]") else x for x in good]}
    result={k:assess(raw(v),baseline,124) for k,v in controls.items()}
    result["uninstrumented_real_baseline"]=assess(baseline,baseline,124)
    assert result["positive_fixture"]["accepted"],result["positive_fixture"]
    assert all(not v["accepted"] for k,v in result.items() if k!="positive_fixture")
    return result
if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("--baseline",type=Path,required=True)
    p.add_argument("--candidate",type=Path)
    p.add_argument("--exit-code",type=int)
    p.add_argument("--selftest",action="store_true")
    p.add_argument("--output",type=Path)
    a=p.parse_args()
    base=a.baseline.read_bytes()
    if a.selftest: result=synthetic_selftest(base)
    elif a.candidate: result=assess(a.candidate.read_bytes(),base,a.exit_code)
    else:p.error("provide --selftest or --candidate")
    data=json.dumps(result,indent=2)+"\n"
    if a.output:a.output.write_text(data)
    print(data,end="")
    if not a.selftest and not result["accepted"]:sys.exit(1)
