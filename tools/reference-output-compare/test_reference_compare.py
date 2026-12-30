import contextlib
import hashlib
import io
import json
import os
import tempfile
import unittest
from pathlib import Path

import reference_compare as r

B = b"noise\n[eval] alpha=7\n=== environment mock\n[eval] beta=8\n"
C = """  memory recall  (effective_limit, CAP=128, DIM=2) : 19 ns/call  (O(CAP), linear)
  memory update  (record_incident)                  : 472 ns/call
     N=    10 CAP=    16: entries     10 | recall     20.2 ns |       288 bytes (    0.3 KB)
  (full guard decision ~40-76 ns — see sim/bench-guard)
summary deterministic=7 other=42 ns
""".encode()
C_TIMING = C.replace(b"19 ns/call",b" 999 ns/call").replace(b"472 ns/call", b"8 ns/call").replace(b"20.2 ns",b"700.25 ns").replace(b"40-76 ns",b"11-123 ns")
D = "alpha\nβeta  \n\nend\n".encode()


class ReferenceTests(unittest.TestCase):
    def test_b_selected_scope_and_negative(self):
        actual=B.replace(b"noise",b"ignored differs")
        negative=actual.replace(b"alpha=7",b"alpha=9")
        report=r.compare(B,actual,"B",negative)
        self.assertEqual(report["status"],"PASS")
        self.assertEqual(report["reference"]["selected_tag_counts"],{"eval":2,"environment":1})
        self.assertEqual(report["reference"]["compared_line_count"],3)
        self.assertEqual(report["first_negative_difference_compared_line"],1)

    def test_b_requires_both_categories_and_exact_starts(self):
        self.assertEqual(r.compare(b"[eval] thing\n",B,"B",B)["status"],"INVALID_INPUT")
        self.assertEqual(r.compare(B,b" [eval] thing\n=== environment x\n","B",B)["status"],"INCOMPLETE")
        self.assertEqual(r.compare(B,b"ordinary unselected\n","B",B)["status"],"INCOMPLETE")

    def test_b_negative_change_only_ignored_line_is_ineffective(self):
        report=r.compare(B,B,"B",B.replace(b"noise",b"altered"))
        self.assertEqual(report["status"],"FAIL")
        self.assertEqual(report["negative_control_status"],"ineffective_matches_reference")

    def test_c_timing_fields_and_full_deterministic_text(self):
        neg=C_TIMING.replace(b"288 bytes",b"999 bytes")
        report=r.compare(C,C_TIMING,"C",neg)
        self.assertEqual(report["status"],"PASS")
        self.assertEqual(report["reference"]["compared_line_count"],5)
        self.assertEqual(sum(report["actual"]["masked_timing_counts"].values()),4)
        self.assertEqual(report["first_negative_difference_compared_line"],3)

    def test_c_retains_cap_dim_entries_ram_and_unmarked_ns(self):
        for old,new in ((b"CAP=128",b"CAP=129"),(b"DIM=2",b"DIM=3"),
                        (b"CAP=    16",b"CAP=    17"),(b"entries     10",b"entries     11"),
                        (b"288 bytes",b"289 bytes"),(b"0.3 KB",b"0.4 KB"),
                        (b"42 ns",b"43 ns"),(b"linear",b"quadratic")):
            with self.subTest(old=old):
                actual=C_TIMING.replace(old,new)
                self.assertEqual(r.compare(C,actual,"C",C_TIMING.replace(b"288 bytes",b"999 bytes"))["status"],"FAIL")

    def test_c_timing_only_control_ineffective(self):
        report=r.compare(C,C_TIMING,"C",C.replace(b"19 ns/call",b"99 ns/call"))
        self.assertEqual(report["status"],"FAIL")
        self.assertEqual(report["negative_control_status"],"ineffective_matches_reference")

    def test_c_literal_marker_cannot_spoof_a_mask(self):
        actual=C_TIMING.replace(b" 999 ns/call",b"<TIMING> ns/call")
        control=C_TIMING.replace(b"288 bytes",b"999 bytes")
        self.assertEqual(r.compare(C,actual,"C",control)["status"],"FAIL")

    def test_c_no_designated_field_not_pass(self):
        self.assertEqual(r.compare(b"ordinary 90 ns\n",C,"C",C)["status"],"INVALID_INPUT")
        self.assertEqual(r.compare(C,b"ordinary 2 ns\n","C",C)["status"],"INCOMPLETE")

    def test_d_and_f_full_lines(self):
        for mode in ("D","F"):
            with self.subTest(mode=mode):
                actual=D.replace(b"\n",b"\r\n").removesuffix(b"\r\n")
                neg=D.replace(b"alpha",b"changed")
                self.assertEqual(r.compare(D,actual,mode,neg)["status"],"PASS")
                self.assertEqual(r.compare(D,D.replace(b"  ",b" "),mode,neg)["status"],"FAIL")
                self.assertEqual(r.compare(D,D.replace(b"\n\n",b"\n"),mode,neg)["status"],"FAIL")

    def test_empty_reference_actual_and_negative(self):
        self.assertEqual(r.compare(b"",D,"D",D)["status"],"INVALID_INPUT")
        self.assertEqual(r.compare(D,b"\n \t\n","D",D)["status"],"INCOMPLETE")
        self.assertEqual(r.compare(D,D,"D",b"")["status"],"INCOMPLETE")
        self.assertEqual(r.compare(D,D,"D")["status"],"INCOMPLETE")

    def test_baseline_mismatch_negative_not_evaluable(self):
        report=r.compare(D,b"other\n","F",b"another\n")
        self.assertEqual(report["status"],"FAIL")
        self.assertEqual(report["negative_control_status"],"not_evaluable_without_matching_baseline")

    def test_strict_utf8_control_and_limits(self):
        for raw in (b"\xff",b"x\r",b"abc\x00",b"a\x1b[1m",b"x"* (r.MAX_INPUT_BYTES+1)):
            with self.subTest(value=raw[:20]):
                with self.assertRaises(r.InputError):
                    r.normalize(raw,"D")

    def test_provenance_and_no_content_echo(self):
        report=r.compare(D,D,"F",b"negative\n")
        self.assertEqual(report["actual"]["raw_sha256"],hashlib.sha256(D).hexdigest())
        self.assertEqual(report["reference"]["canonical_sha256"],report["actual"]["canonical_sha256"])
        self.assertIn("No program",report["limitations"][0])
        self.assertNotIn("alpha",json.dumps(report))

    def test_cli_and_regular_file_checks(self):
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp)
            a,b,c=(root/x for x in ("reference","actual","control"))
            a.write_bytes(D);b.write_bytes(D);c.write_bytes(b"control\n")
            args=["--mode","D","--reference",str(a),"--actual",str(b),"--negative-control",str(c)]
            out=io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(r.main(args),0)
            self.assertEqual(json.loads(out.getvalue())["status"],"PASS")
            with self.assertRaises(r.InputError):
                r.read_regular(root)
            if hasattr(os,"mkfifo"):
                fifo=root/"fifo";os.mkfifo(fifo)
                with self.assertRaises(r.InputError):
                    r.read_regular(fifo)


if __name__ == "__main__":
    unittest.main()
