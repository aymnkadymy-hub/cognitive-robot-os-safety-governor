#!/usr/bin/env python3
"""Deterministic reproduction lever (mirrors .github/workflows/ci.yml checks B, C, D, F).

Runs the four deterministic Software-in-the-Loop suites in --release mode and diffs
their outputs line-for-line against committed results/reference/*.txt files.
"""
from __future__ import annotations

import difflib
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REF_DIR = ROOT / "results" / "reference"


def run_bin(pkg: str) -> list[str]:
    proc = subprocess.run(
        ["cargo", "run", "--quiet", "--release", "-p", pkg],
        cwd=ROOT,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )
    if proc.returncode != 0:
        sys.stderr.write(f"[FAIL] cargo run -p {pkg} exited with {proc.returncode}:\n{proc.stderr}\n")
        sys.exit(proc.returncode)
    return proc.stdout.splitlines()


def read_ref(name: str) -> list[str]:
    return (REF_DIR / name).read_text(encoding="utf-8").splitlines()


def assert_lines_match(label: str, actual: list[str], expected: list[str]) -> None:
    if actual != expected:
        diff = "\n".join(
            difflib.unified_diff(expected, actual, fromfile=f"reference/{label}", tofile=f"actual/{label}", lineterm="")
        )
        sys.stderr.write(f"[FAIL] Reproduction mismatch in {label}:\n{diff}\n")
        sys.exit(1)
    print(f"[OK] {label} matches reference bit-for-bit ({len(actual)} lines)")


def main() -> None:
    # B) Multi-environment evaluation
    b_re = re.compile(r"^\[eval\]|^=== environment")
    b_actual = [ln for ln in run_bin("sil-eval") if b_re.search(ln)]
    b_expect = [ln for ln in read_ref("B-sil-eval.txt") if b_re.search(ln)]
    assert_lines_match("B-sil-eval", b_actual, b_expect)

    # C) Experiment battery (timing lines excluded, matching ci.yml)
    c_re = re.compile(r"ns/call| ns ")
    c_actual = [ln for ln in run_bin("sil-experiments") if not c_re.search(ln)]
    c_expect = [ln for ln in read_ref("C-sil-experiments.txt") if not c_re.search(ln)]
    assert_lines_match("C-sil-experiments", c_actual, c_expect)

    # D) Pareto ablation
    d_actual = run_bin("sil-ablation")
    d_expect = read_ref("D-sil-ablation.txt")
    assert_lines_match("D-sil-ablation", d_actual, d_expect)

    # F) Stress battery
    f_actual = run_bin("sil-stress")
    f_expect = read_ref("F-sil-stress.txt")
    assert_lines_match("F-sil-stress", f_actual, f_expect)

    print("[PASS] All 4 deterministic reference suites (B, C, D, F) reproduced bit-for-bit.")


if __name__ == "__main__":
    main()
