#!/usr/bin/env python3
"""Offline consistency checker for the two recorded classroom-only virtual CI attempts.

No device discovery, emulator execution, controller changes, or physical claims.
This checks archived evidence and optional source/image bytes against a frozen
profile. It cannot authenticate a fresh run or prove the program's safety.
"""
from __future__ import annotations
import argparse
import hashlib
import json
import os
import re
import stat
import sys
from dataclasses import dataclass
from pathlib import Path

MAX_TEXT = 1024 * 1024
MAX_RECEIPT = 8192
PROFILE = "classroom-virtual-ci-53007171856-v1"
SOURCE_REVISIONS = [
    "5e62fd5488eac0c954d7ff001c608be29a6ba4c9",
    "c47a98d67a1797d252d007ddd642ff47445c89a6",
    "362acbd716c41ee3ccab13e7e1c1088110bc7116",
]
SOURCE_HASHES = {
    "components/sel4-memory-pd/Cargo.lock": "837abf70666d9fae5f05887da134d9951a305355cc1f4f09568257255e393c4b",
    "components/sel4-guard-pd/Cargo.lock": "90ebdd4f8a3628f0c400f8b0568f91c2e307c7a6e0035e10501ac1d54f742b92",
    "components/sel4-actuation-pd/Cargo.lock": "c20a70232518ea250330e5eebda67df916625b2027dd9ab99d5b92df15a23a23",
    "kernel/reflex.system": "c45d7a44b63e939513a9df969364dc9b97579ee49417462aa70c22616474be09",
}
IMAGE_HASH = "697a9d5a70131e21d3f3932458d009352e4e3c27797eb3fda6904409b958990f"
PD_HASHES = {
    "microkit-memory-pd.elf": "b0a10f1c433d592ef9d4edaa2aa695a24bc06025087337cc9475d6c0672f954f",
    "microkit-guard-pd.elf": "4424265ed4bd47e0dc1fb82497eacc99987921476501ff032fdd0093afffa83c",
    "microkit-actuation-pd.elf": "9e84eefd91ff9f24a9c02926378357875ae0d6024daeb7f97fa9f6bbf3d0ca85",
}
SDK_PRIMARY = "EFC6142CFE61C255B4CDE9596FBD87E84FA889BB"
RUST_COMMIT = "2972b5e59f1c5529b6ba770437812fd83ab4ebd4"
SCOPE = "educational classroom virtual QEMU only; reported result, not independent safety"
MARKERS = {
    "kernel_userspace": (b"Booting all finished, dropped to user space", False),
    "brain_online": (b"[brain] cognitive PD online (state-perception -> memory -> trained policy)", False),
    "guard_online": (b"[guard] spinal-cord online (prio 254, LEARNED+GENERALIZING envelope: risk-model, tightens-only)", False),
    "body_online": (b"[body] MuJoCo-twin physics PD online (the simulated robot body)", False),
    "loop_started": (b"[body] starting closed loop:", True),
    "completion": (b"[body] ===== closed-loop result =====", False),
    "reported_cycles": (b"[body] cycles=", True),
}
PASS = b"[body] PASS:"
FALL = b"[body] pole fell."
FAULT = re.compile(rb"\bfault\b|\bpanic\b|assertion failed|unhandled exception", re.I)

@dataclass(frozen=True)
class Attempt:
    number: int
    job: int
    serial_sha256: str
    receipt_sha256: str

ATTEMPTS = {
    1: Attempt(1, 164127663263, "a0c21db8a689daf228d8b7772a0e554eebeb4ac1942abf8d80e38ac923a50fb1", "c064e3c83f273baefaa5b990bb8a15f9de03e96ae8c7919034a75c4bd464f62a"),
    2: Attempt(2, 164129953639, "4fa8d45c65024ac7012fa602d1dd7d84333d9cec83e6d723e411820ccbb72be3", "c064e3c83f273baefaa5b990bb8a15f9de03e96ae8c7919034a75c4bd464f62a"),
}

class EvidenceError(ValueError):
    pass

def require(ok: bool, reason: str) -> None:
    if not ok:
        raise EvidenceError(reason)

def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()

def bounded_read(root: Path, rel: str, limit: int = MAX_TEXT) -> bytes:
    # Every relative path is a fixed allowlisted literal, not a log-supplied path.
    path = root / rel
    require(path.is_file() and not path.is_symlink(), "evidence file missing or not regular")
    # Reject paths resolving outside the selected directory.
    require(path.resolve().is_relative_to(root.resolve()), "evidence path outside selected directory")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    fd = os.open(path, flags)
    with os.fdopen(fd, "rb") as stream:
        require(stat.S_ISREG(os.fstat(stream.fileno()).st_mode), "evidence file not regular")
        data = stream.read(limit + 1)
    require(bool(data) and len(data) <= limit and b"\0" not in data, "empty, oversized or non-text evidence")
    return data

def lines(data: bytes) -> list[bytes]:
    require(data.endswith(b"\n"), "incomplete final evidence line")
    require(b"\r" not in data.replace(b"\r\n", b"\n"), "unexpected embedded carriage return")
    return data.replace(b"\r\n", b"\n").split(b"\n")[:-1]

def parse_receipt(data: bytes) -> dict:
    def strict_pairs(items):
        result = {}
        for key, value in items:
            require(key not in result, "duplicate receipt field")
            result[key] = value
        return result
    try:
        result = json.loads(data, object_pairs_hook=strict_pairs)
    except (ValueError, UnicodeError, RecursionError) as error:
        raise EvidenceError("malformed receipt") from error
    expected = {"scope", "process_exit_code", "timeout_after_report_possible", "raw_serial_bytes", "markers_found", "markers_ordered", "fault_observed", "reported_outcome", "observed_completion"}
    require(isinstance(result, dict) and set(result) == expected, "unexpected receipt fields")
    return result

def check_serial(raw: bytes, receipt_raw: bytes) -> dict:
    """Recompute exact-line observation; do not trust receipt flags alone."""
    seq = lines(raw)
    receipt = parse_receipt(receipt_raw)
    require(receipt["scope"] == SCOPE, "wrong observation scope")
    code = receipt["process_exit_code"]
    require(type(code) is int and code in (0, 124), "unexpected process exit")
    require(type(receipt["raw_serial_bytes"]) is int and receipt["raw_serial_bytes"] == len(raw), "serial byte length mismatch")
    require(receipt["timeout_after_report_possible"] is (code == 124), "timeout flag mismatch")
    indices = {}
    for key, (marker, prefix) in MARKERS.items():
        found = [i for i, line in enumerate(seq) if (line.startswith(marker) if prefix else line == marker)]
        require(len(found) == 1, "missing or duplicate complete marker")
        indices[key] = found[0]
    require(indices["kernel_userspace"] < min(indices[k] for k in ("brain_online", "guard_online", "body_online")) and max(indices[k] for k in ("brain_online", "guard_online", "body_online")) < indices["completion"] and indices["body_online"] < indices["loop_started"] < indices["completion"] < indices["reported_cycles"], "marker order mismatch")
    outcomes = [(i, "pass_reported") for i, line in enumerate(seq) if line.startswith(PASS)] + [(i, "pole_fell_reported") for i, line in enumerate(seq) if line == FALL]
    require(len(outcomes) == 1 and outcomes[0][0] > indices["reported_cycles"], "missing, duplicate or contradictory reported outcome")
    require(not FAULT.search(raw), "visible fault marker")
    require(receipt["markers_found"] == dict.fromkeys(MARKERS, True) and isinstance(receipt["markers_found"], dict) and all(value is True for value in receipt["markers_found"].values()), "receipt marker flag mismatch")
    require(receipt["markers_ordered"] is True and receipt["fault_observed"] is False and receipt["observed_completion"] is True, "receipt observation flag mismatch")
    require(receipt["reported_outcome"] == outcomes[0][1], "receipt outcome mismatch")
    timeout_lines = [line for line in seq if re.fullmatch(rb"qemu-system-aarch64: terminating on signal 15 from pid \d+ \(timeout\)", line)]
    require(len(timeout_lines) == (1 if code == 124 else 0), "missing or unexpected timeout observation")
    if code == 124:
        require(seq[-1] == timeout_lines[0], "timeout did not follow reported outcome")
    return {"reported_outcome": outcomes[0][1], "serial_sha256": sha(raw), "serial_bytes": len(raw), "observed_completion": True}

def digest_lines(data: bytes) -> dict[str, str]:
    result = {}
    for line in lines(data):
        match = re.fullmatch(rb"([0-9a-f]{64})  ([A-Za-z0-9_.-]+)", line)
        require(match is not None, "malformed digest line")
        name = match[2].decode("ascii")
        require(name not in result, "duplicate digest name")
        result[name] = match[1].decode("ascii")
    return result

def signature_receipt(status: bytes) -> dict:
    seq = [line.decode("ascii", errors="replace").split() for line in lines(status)]
    require(not any(len(s) > 1 and s[1] in {"BADSIG", "ERRSIG", "REVKEYSIG", "NO_PUBKEY"} for s in seq), "bad or revoked signing status")
    valid = [s for s in seq if len(s) > 1 and s[1] == "VALIDSIG"]
    require(len(valid) == 1 and len(valid[0]) >= 12 and valid[0][-1] == SDK_PRIMARY, "signer primary mismatch")
    try:
        signed_at = int(valid[0][4])
        expiries = [int(s[2]) for s in seq if len(s) == 3 and s[1] == "KEYEXPIRED"]
    except (ValueError, IndexError) as error:
        raise EvidenceError("invalid signing or expiry timestamp") from error
    expired = any(len(s) > 1 and s[1] == "EXPKEYSIG" for s in seq)
    require(not expired or bool(expiries), "expired signer without expiry evidence")
    require(all(signed_at < expiry for expiry in expiries), "signature was not recorded before key expiry")
    return {"historical_validsig_recorded": True, "key_expiry_recorded": expired or bool(expiries)}

def verify(root: Path, attempt: Attempt, source: Path | None = None, image: Path | None = None) -> dict:
    raw = bounded_read(root, "serial.raw.log")
    receipt = bounded_read(root, "virtual-boot-receipt.json", MAX_RECEIPT)
    observed = check_serial(raw, receipt)
    require(sha(raw) == attempt.serial_sha256 and sha(receipt) == attempt.receipt_sha256, "serial or receipt not bound to selected attempt")
    require(lines(bounded_read(root, "source-revisions.txt")) == [v.encode() for v in SOURCE_REVISIONS], "source or workflow revision mismatch")
    expected_inputs = {f"{path}: OK".encode() for path in SOURCE_HASHES}
    checked = lines(bounded_read(root, "input-hashes.log"))
    require(len(checked) == len(expected_inputs) and set(checked) == expected_inputs, "virtual input hash check mismatch")
    require(lines(bounded_read(root, "source-changed-files.txt")) == [p.encode() for p in sorted(p for p in SOURCE_HASHES if p.endswith("Cargo.lock"))], "changed source file scope mismatch")
    require(digest_lines(bounded_read(root,"image-sha256.txt")) == {"loader.img": IMAGE_HASH}, "recorded loader digest mismatch")
    require(digest_lines(bounded_read(root,"pd-sha256.txt")) == PD_HASHES, "recorded PD digest mismatch")
    require(lines(bounded_read(root,"sdk-hash-check.log")) == [b"sdk.tar.gz: OK", b"sdk.tar.gz.asc: OK"], "SDK hash check mismatch")
    signing = signature_receipt(bounded_read(root,"sdk-signature.status"))
    upstream = lines(bounded_read(root,"upstream-source-hash.log"))
    require(len(upstream) == 1 and upstream[0].endswith(b"/rust-sel4.tar.gz: OK"), "upstream archive hash check mismatch")
    require(b"commit-hash: " + RUST_COMMIT.encode() in lines(bounded_read(root,"rustc.txt")), "Rust compiler revision mismatch")
    require(lines(bounded_read(root,"qemu.txt"))[0].startswith(b"QEMU emulator version 10.2.1 "), "QEMU version mismatch")
    for p in ("memory", "guard", "actuation"):
        elf = bounded_read(root, f"{p}-readelf.txt")
        require(re.search(rb"^\s*Machine:\s*AArch64\s*$", elf, re.M) is not None and re.search(rb"^\s*Class:\s*ELF64\s*$", elf, re.M) is not None and re.search(rb"^\s*Type:\s*EXEC \(Executable file\)\s*$", elf, re.M) is not None, "ELF architecture or type mismatch")
    if source is not None:
        for rel, expected in SOURCE_HASHES.items():
            require(sha(bounded_read(source, rel)) == expected, "selected source input bytes mismatch")
    if image is not None:
        require(image.is_file() and not image.is_symlink(), "image not regular")
        # Exact image bytes are optional; the CI artifact only contains digests.
        limit = 64 * 1024 * 1024
        flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
        with os.fdopen(os.open(image, flags), "rb") as f:
            st = os.fstat(f.fileno())
            require(stat.S_ISREG(st.st_mode) and st.st_size <= limit, "image exceeds bounded size or is not regular")
            digest = hashlib.sha256()
            remaining = limit + 1
            while remaining:
                chunk = f.read(min(65536, remaining))
                if not chunk:
                    break
                digest.update(chunk)
                remaining -= len(chunk)
            require(remaining > 0 and digest.hexdigest() == IMAGE_HASH, "selected virtual image bytes mismatch")
    return {"profile": PROFILE, "attempt": attempt.number, "job": attempt.job, **observed, **signing, "recorded_image_sha256": IMAGE_HASH, "optional_source_bytes_checked": source is not None, "optional_image_bytes_checked": image is not None, "scope": "archived educational virtual evidence consistency only; no independent safety claim"}

def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("evidence", type=Path)
    parser.add_argument("--attempt", choices=(1,2), type=int, required=True)
    parser.add_argument("--source", type=Path, help="optional directory containing exact four input files")
    parser.add_argument("--image", type=Path, help="optional exact CI virtual loader bytes")
    args = parser.parse_args()
    try:
        print(json.dumps(verify(args.evidence, ATTEMPTS[args.attempt], args.source, args.image), sort_keys=True))
    except (EvidenceError, OSError, ValueError) as error:
        print(f"NOT VERIFIED: {error if isinstance(error, EvidenceError) else 'missing or unreadable evidence'}", file=sys.stderr)
        return 1
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
