#!/usr/bin/env python3
"""Strict evidence observer; fixture expectations independent of guest source."""
import argparse
import hashlib
import json
from pathlib import Path
import re

BOOT=b"Booting all finished, dropped to user space"
ONLINE={b"[codec-client] ONLINE standalone codec text lab",b"[codec-service] ONLINE standalone codec text lab"}
RESULT=b"[codec-client] RESULT 6/6"
FAULT=re.compile(rb"\bfault\b|\bpanic\b|assertion failed|unhandled exception",re.I)
LIMIT=1024*1024

def fields(*values):
    return b" ".join(str(v).encode("ascii") for v in values)

def expected():
    # Construct the documented V1 format independently; do not import the codec.
    def words(data):
        padded=data.ljust(16,b"\0")
        return int.from_bytes(padded[:8],"little"),int.from_bytes(padded[8:],"little")
    cases=[(1,b"OK",0,1),(2,b"hello",0,2),(3,b"hello",1,2),
           (4,b"hello",2,2),(5,b"hello",3,2),(6,b"12345678",0,3)]
    out=[]
    for seq,text,status,accepted in cases:
        encoded=b"\x01"+seq.to_bytes(4,"big")+bytes([len(text)])+text
        out.append(b"[codec-client] ENC "+fields(seq,len(encoded),*words(encoded)))
        transmitted=encoded
        if status==1: transmitted=b"\x02"+encoded[1:]
        if status==2: transmitted=encoded[:-1]
        if status==3: transmitted=encoded+b"\0"
        req=fields(1,3,len(transmitted),*words(transmitted))
        rs,rl,rw=(seq,len(text),int.from_bytes(text,"little")) if status==0 else (0,0,0)
        decoded=fields(status,rs,rl,rw)
        res=fields(status,4,rs,rl,rw,accepted)
        out.extend((b"[codec-client] TX "+req,b"[codec-service] RX "+req,
                    b"[codec-service] DECODE "+decoded,b"[codec-service] TX "+res,
                    b"[codec-client] RX "+res))
    return out+[RESULT]

def check(raw,rc):
    if not raw or len(raw)>LIMIT or b"\0" in raw or not raw.endswith(b"\n"):
        return False,"missing, incomplete or oversized serial"
    data=raw.replace(b"\r\n",b"\n")
    if b"\r" in data or FAULT.search(raw):return False,"invalid serial or visible fault"
    lines=data.split(b"\n")[:-1]
    if lines.count(BOOT)!=1:return False,"kernel boot marker missing/duplicate"
    evidence=[line for line in lines if line.startswith((b"[codec-client]",b"[codec-service]"))]
    if len(evidence)<2 or set(evidence[:2])!=ONLINE or any(lines.index(x)<lines.index(BOOT) for x in ONLINE):
        return False,"both distinct PD startup markers required after boot"
    if evidence[2:]!=expected():return False,"ordered request/response evidence mismatch"
    if rc not in (0,124):return False,"unexpected host exit"
    if rc==124 and not re.fullmatch(rb"qemu-system-aarch64: terminating on signal 15 from pid \d+ \(timeout\)",lines[-1]):
        return False,"timeout marker missing"
    return True,"six independently matched encoded/decoded text round trips (3 accepted, 3 codec rejections)"

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("serial",type=Path);p.add_argument("--returncode",type=int,required=True);p.add_argument("--receipt",type=Path,required=True);a=p.parse_args()
    with a.serial.open("rb") as f:raw=f.read(LIMIT+1)
    ok,reason=check(raw,a.returncode)
    receipt={"scope":"standalone educational codec text IPC only; not CROS, hardware, operational service, timing or safety validation","serial_sha256":hashlib.sha256(raw).hexdigest(),"serial_bytes":len(raw),"host_exit":a.returncode,"six_round_trips_matched":ok,"reason":reason}
    a.receipt.write_text(json.dumps(receipt,indent=2)+"\n");print(json.dumps(receipt));return 0 if ok else 1
if __name__=="__main__":raise SystemExit(main())
