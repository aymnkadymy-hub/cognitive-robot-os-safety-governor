#!/usr/bin/env python3
"""Bound and stop only a stock Microkit hello emulator; keep failure evidence."""
import hashlib
import json
import os
import selectors
import signal
import subprocess
import sys
import time
from pathlib import Path

from check import BOOT, HELLO, MAX_LOG_BYTES, PROTOCOL

DEADLINE_SECONDS = 3.0
CLEANUP_SECONDS = 0.5


def observe(out: Path) -> int:
    interrupted = False

    def interrupt(_signum, _frame):
        nonlocal interrupted
        interrupted = True

    signal.signal(signal.SIGTERM, interrupt)
    signal.signal(signal.SIGINT, interrupt)
    digest = hashlib.sha256()
    used = 0
    partial = b""
    boot_seen = False
    hello_seen = False
    reason = "launch-failed"
    requested = False
    proc = None
    rc = None
    # A fresh run directory is required; no prior log can be overwritten.
    with (out / "serial.log").open("xb") as log:
        try:
            proc = subprocess.Popen(
                [
                    "qemu-system-aarch64",
                    "-machine", "virt,virtualization=on",
                    "-cpu", "cortex-a53",
                    "-m", "size=2G",
                    "-nographic", "-nic", "none",
                    "-device", f"loader,file={out / 'build/loader.img'},addr=0x70000000,cpu-num=0",
                ],
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                start_new_session=True,
            )
            assert proc.stdout is not None
            with selectors.DefaultSelector() as selector:
                selector.register(proc.stdout, selectors.EVENT_READ)
                deadline = time.monotonic() + DEADLINE_SECONDS
                while True:
                    if interrupted:
                        reason = "interrupted"
                        break
                    remaining = deadline - time.monotonic()
                    if remaining <= 0:
                        reason = "deadline"
                        break
                    if not selector.select(min(remaining, 0.05)):
                        if proc.poll() is not None:
                            reason = "natural-exit"
                            break
                        continue
                    data = os.read(proc.stdout.fileno(), 4096)
                    if not data:
                        reason = "natural-exit"
                        break
                    count = min(len(data), MAX_LOG_BYTES - used)
                    log.write(data[:count])
                    log.flush()
                    digest.update(data[:count])
                    used += count
                    if count != len(data):
                        reason = "output-limit"
                        break
                    # The online observer only notices complete ordered lines;
                    # the separate offline checker rechecks the entire log.
                    partial += data
                    complete = partial.split(b"\n")
                    partial = complete.pop()
                    for line in complete:
                        line = line.rstrip(b"\r")
                        if line == BOOT:
                            boot_seen = True
                        if line == HELLO and boot_seen:
                            hello_seen = True
                    if hello_seen:
                        reason = "markers-observed"
                        break
        except OSError:
            reason = "observer-error" if proc is not None else "launch-failed"
        finally:
            if proc is not None:
                # Do not treat a child that has already exited as deliberately
                # stopped. Signal only this observer's own child process group.
                if interrupted:
                    reason = "interrupted"
                if proc.poll() is None:
                    try:
                        os.killpg(proc.pid, signal.SIGTERM)
                        requested = reason == "markers-observed"
                    except ProcessLookupError:
                        reason = "natural-exit"
                    try:
                        proc.wait(timeout=CLEANUP_SECONDS)
                    except subprocess.TimeoutExpired:
                        reason = "forced-kill"
                        requested = False
                        try:
                            os.killpg(proc.pid, signal.SIGKILL)
                        except ProcessLookupError:
                            pass
                        proc.wait(timeout=CLEANUP_SECONDS)
                elif reason == "markers-observed":
                    reason = "natural-exit"
                rc = proc.returncode
                if proc.stdout is not None:
                    proc.stdout.close()
    if interrupted:
        reason = "interrupted"
        requested = False
    receipt = {
        "protocol": PROTOCOL,
        "reason": reason,
        "termination_requested": requested,
        "returncode": rc,
        "serial_sha256": digest.hexdigest(),
    }
    # Commit the receipt only after cleanup. A hard external kill leaves no
    # final receipt, which cannot pass the independent evidence check.
    pending = out / "observation.pending"
    with pending.open("x", encoding="utf-8") as stream:
        json.dump(receipt, stream, sort_keys=True)
        stream.write("\n")
    pending.rename(out / "observation.json")
    return 0


def main() -> int:
    if len(sys.argv) != 2:
        return 2
    out = Path(sys.argv[1]).resolve()
    if not (out / "build/loader.img").is_file():
        print("NOT VERIFIED: stock image missing", file=sys.stderr)
        return 1
    return observe(out)


if __name__ == "__main__":
    raise SystemExit(main())
