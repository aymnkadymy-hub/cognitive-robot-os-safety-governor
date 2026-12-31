"""Synthetic controls. No SDK, virtual machine, or CROS runtime is executed."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import unittest

from check import BOOT, HELLO, MAX_LOG_BYTES, PROTOCOL, check

GOOD = BOOT + b"\n" + HELLO + b"\n"
TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parent.parent


def receipt(raw, **changes):
    fields = {
        "protocol": PROTOCOL,
        "reason": "markers-observed",
        "termination_requested": True,
        "returncode": -15,
        "serial_sha256": hashlib.sha256(raw).hexdigest(),
    }
    fields.update(changes)
    return json.dumps(fields).encode()


class EvidenceTests(unittest.TestCase):
    def test_complete_lines_and_serial_crlf(self):
        for data in (GOOD, GOOD.replace(b"\n", b"\r\n")):
            self.assertIsNone(check(data, receipt(data)))
        self.assertIsNone(check(GOOD, receipt(GOOD, returncode=0)))

    def test_invalid_evidence(self):
        for raw in [
            b"", BOOT + b"\n", HELLO + b"\n", HELLO + b"\n" + BOOT + b"\n",
            GOOD + HELLO + b"\n", BOOT + b"\n" + b"hello, world!\n",
            GOOD[:-1], b"prefix " + GOOD, GOOD + b"x" * MAX_LOG_BYTES, GOOD + b"\0",
        ]:
            with self.subTest(raw_length=len(raw)):
                self.assertIsNotNone(check(raw, receipt(raw)))
        for change in [
            {"reason": "natural-exit"}, {"reason": "deadline"}, {"reason": "interrupted"},
            {"reason": "forced-kill"}, {"termination_requested": False},
            {"returncode": -9}, {"serial_sha256": "wrong"},
        ]:
            with self.subTest(change=change):
                self.assertIsNotNone(check(GOOD, receipt(GOOD, **change)))
        self.assertIsNotNone(check(GOOD, b""))

    def test_stock_entrypoint_and_observer_with_inert_stubs(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "scripts").mkdir()
            (root / "kernel").mkdir()
            (root / "tools" / TOOLS.name).mkdir(parents=True)
            bin_path = root / "bin"
            bin_path.mkdir()
            shutil.copy(ROOT / "scripts/build.sh", root / "scripts/build.sh")
            for name in ("check.py", "observe.py"):
                shutil.copy(TOOLS / name, root / "tools" / TOOLS.name / name)
            stub = bin_path / "distrobox"
            stub.write_text(
                "#!/usr/bin/env bash\nset -eu\n"
                'out="${@: -2:1}"; observer="${@: -1}"\n'
                'test -d "$out"\n'
                'mkdir "$out/build"; : >"$out/build/loader.img"\n'
                'exec python3 "$observer" "$out"\n'
            )
            stub.chmod(0o700)
            qemu = bin_path / "qemu-system-aarch64"
            qemu.write_text(
                "#!/usr/bin/env bash\nset -eu\n"
                'case "$MOCK_CASE" in\n'
                "good) printf '%s\\n%s\\n' "
                "'Booting all finished, dropped to user space' 'hello, world'; sleep 30;;\n"
                "blank) exit 0;;\n"
                "one) printf '%s\\n' 'Booting all finished, dropped to user space'; exit 0;;\n"
                "esac\n"
            )
            qemu.chmod(0o700)
            for case in ("good", "blank", "one"):
                with self.subTest(case=case):
                    env = os.environ.copy()
                    env["PATH"] = str(bin_path) + os.pathsep + env["PATH"]
                    env["MOCK_CASE"] = case
                    start = time.monotonic()
                    result = subprocess.run(
                        ["bash", str(root / "scripts/build.sh"), "sel4"],
                        cwd=root, env=env, capture_output=True, timeout=10, text=True,
                    )
                    self.assertEqual(result.returncode == 0, case == "good")
                    self.assertEqual(
                        "stock seL4 hello markers observed and emulator stopped" in result.stdout,
                        case == "good",
                    )
                    if case == "good":
                        self.assertLess(time.monotonic() - start, 2.5)
            self.assertEqual(len(list((root / "kernel").glob("build-stock-hello.*"))), 3)


if __name__ == "__main__":
    unittest.main()
