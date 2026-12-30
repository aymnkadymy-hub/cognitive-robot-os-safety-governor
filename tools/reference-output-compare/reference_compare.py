#!/usr/bin/env python3
"""Standalone text reference comparator. Never runs an experiment or another program."""
from __future__ import annotations

import argparse
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import sys

VERSION = "0.1.0"
MAX_INPUT_BYTES = 1_048_576
MODES = ("B", "C", "D", "F")
NUM = r"[0-9]+(?:\.[0-9]+)?"

# These are narrowly scoped text-format normalizations, not experiment or hardware logic.
# Prefix/suffix capture groups retain all text other than the documented dynamic timing slot.
TIMING_PATTERNS = (
    ("recall_ns_per_call", re.compile(
        rf"^(  memory recall  \(effective_limit, CAP=[0-9]+, DIM=[0-9]+\)[ \t]*:)[ \t]+{NUM}( ns/call.*)$"
    )),
    ("update_ns_per_call", re.compile(
        rf"^(  memory update  \(record_incident\)[ \t]*:)[ \t]+{NUM}( ns/call.*)$"
    )),
    ("table_recall_ns", re.compile(
        rf"^( +N= *[0-9]+ CAP= *[0-9]+: entries +[0-9]+ \| recall)[ \t]+{NUM}( ns \|.*)$"
    )),
    ("guard_range_ns", re.compile(
        rf"^(  \(full guard decision ~){NUM}-{NUM}( ns — see sim/bench-guard\))$"
    )),
)

SCOPES = {
    "B": "Ordered full lines beginning exactly [eval] or === environment; other lines intentionally excluded. Both categories required.",
    "C": "Ordered full lines; mask only numeric timing slots on four explicitly designated line shapes. All other text retained.",
    "D": "Ordered full lines; CRLF/LF equivalence and optional terminal newline only. Other characters retained.",
    "F": "Ordered full lines; CRLF/LF equivalence and optional terminal newline only. Other characters retained.",
}


class InputError(ValueError):
    pass


@dataclass
class Normalized:
    lines: list[str]
    mask_kinds: list[str | None]
    raw_sha256: str
    raw_bytes: int
    raw_lines: int
    tag_counts: dict[str, int]
    timing_counts: dict[str, int]
    issue: str | None

    @property
    def comparison_rows(self) -> list[tuple[str, str | None]]:
        # Keep actual normalization markers separate from literal marker text.
        return list(zip(self.lines, self.mask_kinds))

    @property
    def canonical_sha256(self) -> str:
        # Structured serialization preserves line boundaries, empty lines, and
        # whether a timing field was actually matched rather than supplied literally.
        data = json.dumps(self.comparison_rows, ensure_ascii=True, separators=(",", ":")).encode()
        return hashlib.sha256(data).hexdigest()

    def summary(self) -> dict:
        return {
            "raw_sha256": self.raw_sha256,
            "raw_bytes": self.raw_bytes,
            "raw_line_count": self.raw_lines,
            "compared_line_count": len(self.lines),
            "canonical_sha256": self.canonical_sha256,
            "selected_tag_counts": self.tag_counts,
            "masked_timing_counts": self.timing_counts,
            "issue": self.issue,
        }


def decode(raw: bytes) -> list[str]:
    if len(raw) > MAX_INPUT_BYTES:
        raise InputError("input exceeds byte limit")
    try:
        text = raw.decode("utf-8", errors="strict")
    except UnicodeDecodeError as exc:
        raise InputError("input is not strict UTF-8") from exc
    text = text.replace("\r\n", "\n")
    if any((ord(ch) < 32 and ch not in ("\n", "\t")) or
           0x7F <= ord(ch) <= 0x9F for ch in text):
        raise InputError("unsupported control character (including lone CR)")
    # A final LF terminates rather than adds a line. Interior blank lines are retained.
    return text.removesuffix("\n").split("\n") if text else []


def normalize(raw: bytes, mode: str) -> Normalized:
    if mode not in MODES:
        raise InputError("unknown mode")
    lines = decode(raw)
    tags = {"eval": 0, "environment": 0}
    timings = {label: 0 for label, _ in TIMING_PATTERNS}
    selected = []
    mask_kinds = []
    issue = None
    if not any(line.strip() for line in lines):
        issue = "blank input"
    if mode == "B":
        for line in lines:
            if line.startswith("[eval]"):
                tags["eval"] += 1
                selected.append(line)
            elif line.startswith("=== environment"):
                tags["environment"] += 1
                selected.append(line)
        if not all(tags.values()):
            issue = issue or "required selected-tag category missing"
    elif mode == "C":
        for line in lines:
            matched = False
            for label, pattern in TIMING_PATTERNS:
                hit = pattern.fullmatch(line)
                if hit:
                    # Only the numeric field (and its format padding) is replaced.
                    marker = "<TIMING>" if label == "guard_range_ns" else " <TIMING>"
                    selected.append(hit.group(1) + marker + hit.group(2))
                    mask_kinds.append(label)
                    timings[label] += 1
                    matched = True
                    break
            if not matched:
                selected.append(line)
                mask_kinds.append(None)
        if not sum(timings.values()):
            issue = issue or "no designated timing field found"
    else:
        selected = lines
    if not any(line.strip() for line in selected):
        issue = issue or "no nonempty compared lines"
    if mode != "C":
        mask_kinds = [None] * len(selected)
    return Normalized(selected, mask_kinds, hashlib.sha256(raw).hexdigest(), len(raw), len(lines),
                      tags if mode == "B" else {}, timings if mode == "C" else {}, issue)


def first_difference(left: list[tuple[str, str | None]], right: list[tuple[str, str | None]]) -> int | None:
    """One-based compared-line position only; do not echo potentially private contents."""
    for pos, (a, b) in enumerate(zip(left, right), 1):
        if a != b:
            return pos
    return min(len(left), len(right)) + 1 if len(left) != len(right) else None


def compare(reference: bytes, actual: bytes, mode: str,
            negative: bytes | None = None) -> dict:
    ref = normalize(reference, mode)
    got = normalize(actual, mode)
    neg = normalize(negative, mode) if negative is not None else None
    baseline_equal = None if ref.issue or got.issue else ref.comparison_rows == got.comparison_rows
    negative_status = "missing"
    if neg is not None:
        if ref.issue or neg.issue:
            negative_status = "unusable"
        elif baseline_equal is not True:
            negative_status = "not_evaluable_without_matching_baseline"
        elif neg.comparison_rows == ref.comparison_rows:
            negative_status = "ineffective_matches_reference"
        else:
            negative_status = "detected_mismatch"
    if ref.issue:
        status = "INVALID_INPUT"
    elif got.issue:
        status = "INCOMPLETE"
    elif baseline_equal is False or negative_status == "ineffective_matches_reference":
        status = "FAIL"
    elif negative_status != "detected_mismatch":
        status = "INCOMPLETE"
    else:
        status = "PASS"
    return {
        "version": VERSION,
        "mode": mode,
        "status": status,
        "scope": SCOPES[mode],
        "reference": ref.summary(),
        "actual": got.summary(),
        "negative_control": neg.summary() if neg else None,
        "baseline": "match" if baseline_equal is True else "mismatch" if baseline_equal is False else "not_evaluable",
        "negative_control_status": negative_status,
        "first_baseline_difference_compared_line": first_difference(ref.comparison_rows, got.comparison_rows)
            if baseline_equal is False else None,
        "first_negative_difference_compared_line": first_difference(ref.comparison_rows, neg.comparison_rows)
            if negative_status == "detected_mismatch" and neg else None,
        "limitations": [
            "Only explicitly supplied text files were compared. No program, experiment, simulation, hardware or contributor code was run.",
            "A match covers this normalization/selection scope only, not complete behavior or real-world correctness.",
            "Timing values in mode C are intentionally unassessed; timing and performance cannot be inferred.",
            "Negative controls are supplied text values, not evidence that a mutation was executed.",
            "Hashes identify supplied bytes or normalized line sequences, not source authenticity or execution provenance.",
        ],
    }


def read_regular(path: Path) -> bytes:
    fd = os.open(path, os.O_RDONLY | getattr(os, "O_NONBLOCK", 0))
    try:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            raise InputError("input must be a regular file")
        with os.fdopen(fd,"rb",closefd=False) as handle:
            raw = handle.read(MAX_INPUT_BYTES+1)
        if len(raw) > MAX_INPUT_BYTES:
            raise InputError("input exceeds byte limit")
        return raw
    finally:
        os.close(fd)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=MODES, required=True)
    parser.add_argument("--reference", type=Path, required=True)
    parser.add_argument("--actual", type=Path, required=True)
    parser.add_argument("--negative-control", type=Path)
    args = parser.parse_args(argv)
    try:
        report = compare(read_regular(args.reference), read_regular(args.actual), args.mode,
                         read_regular(args.negative_control) if args.negative_control else None)
    except (InputError, OSError) as exc:
        report = {"version":VERSION,"mode":args.mode,"status":"INVALID_INPUT",
                  "scope":SCOPES[args.mode],
                  "error":str(exc) if isinstance(exc,InputError) else "could not read supplied file",
                  "limitations":["No experiment, simulation or external program was run."]}
    print(json.dumps(report, ensure_ascii=True, indent=2, sort_keys=True))
    return {"PASS":0,"FAIL":1,"INCOMPLETE":2,"INVALID_INPUT":2}[report["status"]]


if __name__ == "__main__":
    raise SystemExit(main())
