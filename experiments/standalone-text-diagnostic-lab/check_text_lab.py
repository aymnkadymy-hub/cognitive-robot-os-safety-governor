#!/usr/bin/env python3
"""Strict evidence observer; fixture expectations independent of guest source."""
import argparse
import hashlib
import json
from pathlib import Path
import re

BOOT=b"Booting all finished, dropped to user space"
ONLINE={b"[text-client] ONLINE standalone text lab",b"[text-service] ONLINE standalone text lab"}
RESULT=b"[text-client] RESULT 6/6"
FAULT=re.compile(rb"\bfault\b|\bpanic\b|assertion failed|unhandled exception",re.I)
LIMIT=1024*1024

def fields(*values):
    return b" ".join(str(v).encode("ascii") for v in values)

def expected():
    word=lambda text:int.from_bytes(text, "little")
    # Read-only fixed text, with independent accepted-count oracle.
    fixtures=[(1,3,1,5,word(b"hello"),0,1),(1,3,2,0,0,0,2),
              (2,3,3,5,word(b"hello"),1,2),(1,2,4,5,0,1,2),
              (1,3,5,9,word(b"12345678"),1,2),(1,3,6,8,word(b"12345678"),0,3)]
    out=[]
    for version,count,seq,length,payload,status,accepted in fixtures:
        req=fields(version,count,seq,length,payload)
        res=fields(status,4,seq,length if status==0 else 0,payload if status==0 else 0,accepted)
        out.extend((b"[text-client] TX "+req,b"[text-service] RX "+req,
                    b"[text-service] TX "+res,b"[text-client] RX "+res))
    return out+[RESULT]

def check(raw,rc):
    if not raw or len(raw)>LIMIT or b"\0" in raw or not raw.endswith(b"\n"):
        return False,"missing, incomplete or oversized serial"
    data=raw.replace(b"\r\n",b"\n")
    if b"\r" in data or FAULT.search(raw):return False,"invalid serial or visible fault"
    lines=data.split(b"\n")[:-1]
    if lines.count(BOOT)!=1:return False,"kernel boot marker missing/duplicate"
    evidence=[line for line in lines if line.startswith((b"[text-client]",b"[text-service]"))]
    if len(evidence)<2 or set(evidence[:2])!=ONLINE or any(lines.index(x)<lines.index(BOOT) for x in ONLINE):
        return False,"both distinct PD startup markers required after boot"
    if evidence[2:]!=expected():return False,"ordered request/response evidence mismatch"
    if rc not in (0,124):return False,"unexpected host exit"
    if rc==124 and not re.fullmatch(rb"qemu-system-aarch64: terminating on signal 15 from pid \d+ \(timeout\)",lines[-1]):
        return False,"timeout marker missing"
    return True,"six independently matched client/service observations (3 accepted, 3 rejected)"

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("serial",type=Path);p.add_argument("--returncode",type=int,required=True);p.add_argument("--receipt",type=Path,required=True);a=p.parse_args()
    with a.serial.open("rb") as f:raw=f.read(LIMIT+1)
    ok,reason=check(raw,a.returncode)
    receipt={"scope":"standalone educational virtual text IPC only; not CROS, hardware, operational service, timing or safety validation","serial_sha256":hashlib.sha256(raw).hexdigest(),"serial_bytes":len(raw),"host_exit":a.returncode,"six_round_trips_matched":ok,"reason":reason}
    a.receipt.write_text(json.dumps(receipt,indent=2)+"\n");print(json.dumps(receipt));return 0 if ok else 1
if __name__=="__main__":raise SystemExit(main())
