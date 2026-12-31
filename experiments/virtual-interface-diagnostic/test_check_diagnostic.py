import unittest
import check_diagnostic as d

class TestEvidence(unittest.TestCase):
    def test_complete(self):
        lines=[d.BOOT,d.ONLINE,*d.CHECKS,d.RESULT]
        self.assertTrue(d.check(b'\r\n'.join(lines)+b'\r\n',0)[0])
        self.assertTrue(d.check(b'\n'.join(lines+[b'qemu-system-aarch64: terminating on signal 15 from pid 1 (timeout)'])+b'\n',124)[0])
    def test_rejects_bad(self):
        good=[d.BOOT,d.ONLINE,*d.CHECKS,d.RESULT]
        for bad in [good[:-1],good+[d.RESULT],[d.ONLINE,d.BOOT,*d.CHECKS,d.RESULT],good+[b'VM fault'],good+[b'[vdev-diag] CHECK console_fifo FAIL'],good+[b'[vdev-diag] RESULT 9/8']]:
            self.assertFalse(d.check(b'\n'.join(bad)+b'\n',0)[0])
        self.assertFalse(d.check(b'\n'.join(good),0)[0]);self.assertFalse(d.check(b'\n'.join(good)+b'\n',124)[0]);self.assertFalse(d.check(b'\n'.join(good)+b'\n',137)[0])
    def test_rejects_v1_markers(self):
        good=[d.BOOT,d.ONLINE,*d.CHECKS,d.RESULT]
        for index,replacement in [(1,b'[vdev-diag] ONLINE standalone no_std virtual mock services'),(7,b'[vdev-diag] CHECK metadata_presence_not_compatibility PASS')]:
            bad=good.copy();bad[index]=replacement
            self.assertFalse(d.check(b'\n'.join(bad)+b'\n',0)[0])
if __name__=='__main__': unittest.main()
