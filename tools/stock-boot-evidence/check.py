#!/usr/bin/env python3
"""Check bounded observations of the stock upstream Microkit hello only."""
import argparse
import hashlib
import json
import sys
from pathlib import Path

MAX_LOG_BYTES = 1024 * 1024
BOOT = b"Booting all finished, dropped to user space"
HELLO = b"hello, world"
PROTOCOL = "stock-hello-observation-v1"


def check(raw: bytes, receipt: bytes) -> str | None:
    """Return a failure reason, or None for a complete bounded observation."""
    if not raw or len(raw) > MAX_LOG_BYTES or b"\0" in raw:
        return "missing, oversized or non-text serial evidence"
    try:
        data = json.loads(receipt)
    except (ValueError, UnicodeError):
        return "missing or malformed observation receipt"
    if (
        not isinstance(data, dict)
        or set(data) != {
            "protocol", "reason", "termination_requested", "returncode",
            "serial_sha256",
        }
        or data["protocol"] != PROTOCOL
        or data["reason"] != "markers-observed"
        or data["termination_requested"] is not True
        or type(data["returncode"]) is not int
        or data["returncode"] not in (0, -15)
    ):
        return "no confirmed intentional stop after the markers"
    if data["serial_sha256"] != hashlib.sha256(raw).hexdigest():
        return "serial hash does not match receipt"
    # Only newline-terminated lines count. Serial CRLF is allowed.
    lines = [line.rstrip(b"\r") for line in raw.split(b"\n")[:-1]]
    if lines.count(BOOT) != 1 or lines.count(HELLO) != 1:
        return "expected exactly one complete boot line and one hello line"
    if lines.index(BOOT) >= lines.index(HELLO):
        return "boot and hello lines are out of order"
    return None


def bounded_read(path: Path, limit: int) -> bytes:
    if not path.is_file():
        raise OSError("not a regular evidence file")
    with path.open("rb") as stream:
        return stream.read(limit + 1)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("serial_log", type=Path)
    parser.add_argument("observation", type=Path)
    args = parser.parse_args()
    try:
        receipt = bounded_read(args.observation, 4096)
        if len(receipt) > 4096:
            reason = "oversized observation receipt"
        else:
            reason = check(bounded_read(args.serial_log, MAX_LOG_BYTES), receipt)
    except OSError:
        reason = "missing or unreadable evidence file"
    if reason:
        print(f"NOT VERIFIED: {reason}", file=sys.stderr)
        return 1
    print("Verified stock hello observation: boot and hello lines, then intentional stop")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
