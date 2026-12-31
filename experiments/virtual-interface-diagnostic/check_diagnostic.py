#!/usr/bin/env python3
"""Independently check complete recorded lines from the standalone virtual mock PD."""
import argparse
import hashlib
import json
import re
from pathlib import Path

BOOT=b"Booting all finished, dropped to user space"
ONLINE=b"[vdev-diag] ONLINE standalone no_std virtual mock services V2"
NAMES=("registry_lifecycle","descriptor_bounds","console_fifo","log_fifo","manual_clock","version_gate_accept_1_reject_0_2_65535","readiness_snapshot_not_live","descriptive_identity_not_authentication")
CHECKS=tuple(b"[vdev-diag] CHECK "+name.encode()+b" PASS" for name in NAMES)
RESULT=b"[vdev-diag] RESULT 8/8"
FAULT=re.compile(rb"\bfault\b|\bpanic\b|assertion failed|unhandled exception", re.I)
LIMIT=1024*1024

def check(raw:bytes, returncode:int):
    if not raw or len(raw)>LIMIT or not raw.endswith(b"\n") or b"\0" in raw:
        return False,"missing, partial or oversized serial data"
    data=raw.replace(b"\r\n",b"\n")
    if b"\r" in data or FAULT.search(raw): return False,"malformed or visible fault marker"
    lines=data.split(b"\n")[:-1]
    required=(BOOT,ONLINE,*CHECKS,RESULT)
    if any(lines.count(x)!=1 for x in required): return False,"missing or duplicate complete marker"
    if [lines.index(x) for x in required]!=sorted(lines.index(x) for x in required): return False,"marker sequence mismatch"
    diagnostic=[line for line in lines if line.startswith(b"[vdev-diag]")]
    if diagnostic!=[ONLINE,*CHECKS,RESULT]: return False,"unexpected diagnostic marker"
    if returncode not in (0,124): return False,"unexpected host exit"
    if returncode==124 and not re.fullmatch(rb"qemu-system-aarch64: terminating on signal 15 from pid \d+ \(timeout\)",lines[-1]):
        return False,"timeout evidence missing"
    return True,"all standalone mock check markers observed"

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('serial',type=Path);p.add_argument('--returncode',type=int,required=True);p.add_argument('--receipt',type=Path,required=True);a=p.parse_args()
    with a.serial.open('rb') as f: raw=f.read(LIMIT+1)
    ok,reason=check(raw,a.returncode)
    receipt={'scope':'standalone V2 educational virtual mock interfaces only; not CROS integration, physical I/O, actual time or safety validation','serial_sha256':hashlib.sha256(raw).hexdigest(),'serial_bytes':len(raw),'host_exit':a.returncode,'eight_program_reported_checks_observed':ok,'reason':reason}
    a.receipt.write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt));return 0 if ok else 1

if __name__=='__main__': raise SystemExit(main())
