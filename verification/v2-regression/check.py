#!/usr/bin/env python3
"""Compare one V2 run with the pinned observed baseline plus a text negative control."""
import argparse
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "tools/reference-output-compare"))
from reference_compare import compare, read_regular

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("B", "C", "D", "F"))
    parser.add_argument("actual", type=Path)
    args = parser.parse_args()
    ref = read_regular(HERE / (args.mode + ".txt"))
    actual = read_regular(args.actual)
    lines = ref.splitlines(keepends=True)
    pos = next(i for i, line in enumerate(lines) if line.startswith(b"[eval]")) if args.mode == "B" else 0
    lines[pos] = lines[pos].rstrip(b"\r\n") + b" [intentional text change]\n"
    report = compare(ref, actual, args.mode, b"".join(lines))
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0 if report["status"] == "PASS" else 1

if __name__ == "__main__":
    raise SystemExit(main())
