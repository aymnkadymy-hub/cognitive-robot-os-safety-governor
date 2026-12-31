#!/usr/bin/env python3
"""Capture real process stdout/stderr as observed by the host. No timing inference."""
import argparse, base64, hashlib, json, subprocess, sys, time
from pathlib import Path
p=argparse.ArgumentParser()
p.add_argument("--out",type=Path,required=True)
p.add_argument("command",nargs=argparse.REMAINDER)
a=p.parse_args()
argv=a.command
if argv and argv[0]=="--":argv=argv[1:]
if not argv:p.error("provide explicit process argv after --")
a.out.mkdir(parents=True,exist_ok=False)
start=time.monotonic_ns()
seq=0; bytes_seen=0; digest=hashlib.sha256()
with (a.out/"serial.raw.log").open("xb") as raw,(a.out/"serial-observation.jsonl").open("x") as events:
    proc=subprocess.Popen(argv,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    assert proc.stdout is not None
    for chunk in iter(lambda:proc.stdout.readline(),b""):
        elapsed=time.monotonic_ns()-start
        raw.write(chunk);raw.flush()
        digest.update(chunk);bytes_seen+=len(chunk)
        events.write(json.dumps({"sequence":seq,"host_observed_elapsed_ns":elapsed,"bytes_base64":base64.b64encode(chunk).decode("ascii")})+"\n");events.flush()
        sys.stdout.buffer.write(chunk);sys.stdout.buffer.flush()
        seq+=1
    rc=proc.wait()
receipt={"argv":argv,"exit_code":rc,"line_observations":seq,"bytes":bytes_seen,"sha256":digest.hexdigest(),"scope":"host observation timestamps only; buffering/virtual scheduling/serial output prevent hard-real-time inference"}
(a.out/"serial-observation-receipt.json").write_text(json.dumps(receipt,indent=2)+"\n")
raise SystemExit(rc if rc>=0 else 128-rc)
