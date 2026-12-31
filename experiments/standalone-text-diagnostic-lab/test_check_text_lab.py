import unittest
import check_text_lab as c

class CheckTextLab(unittest.TestCase):
    def setUp(self):
        self.lines=[c.BOOT,*sorted(c.ONLINE),*c.expected()]
    def test_complete_and_timeout(self):
        self.assertTrue(c.check(b"\r\n".join(self.lines)+b"\r\n",0)[0])
        end=b"qemu-system-aarch64: terminating on signal 15 from pid 1 (timeout)"
        self.assertTrue(c.check(b"\n".join(self.lines+[end])+b"\n",124)[0])
    def test_absent_duplicate_reordered(self):
        for i in range(1,len(self.lines)):
            with self.subTest(index=i):
                self.assertFalse(c.check(b"\n".join(self.lines[:i]+self.lines[i+1:])+b"\n",0)[0])
                self.assertFalse(c.check(b"\n".join(self.lines[:i]+[self.lines[i]]+self.lines[i:])+b"\n",0)[0])
        other=self.lines.copy();other[3],other[4]=other[4],other[3]
        self.assertFalse(c.check(b"\n".join(other)+b"\n",0)[0])
    def test_malformed_evidence(self):
        for i in range(3,len(self.lines)-1):
            other=self.lines.copy();other[i]+=b" 999"
            self.assertFalse(c.check(b"\n".join(other)+b"\n",0)[0])
        for event in [b"fault",b"[codec-service] INIT_FAIL",b"[codec-client] BAD_REPLY_COUNT 3"]:
            self.assertFalse(c.check(b"\n".join(self.lines+[event])+b"\n",0)[0])
        self.assertFalse(c.check(b"\n".join(self.lines),0)[0])
        self.assertFalse(c.check(b"\n".join(self.lines)+b"\n",124)[0])
        self.assertFalse(c.check(b"\n".join(self.lines)+b"\n",137)[0])
    def test_one_role_only(self):
        for role in [b"[codec-service]",b"[codec-client]"]:
            self.assertFalse(c.check(b"\n".join(x for x in self.lines if not x.startswith(role))+b"\n",0)[0])
    def test_old_lab_and_wrong_codec_status(self):
        old=[x.replace(b"[codec-client]",b"[text-client]").replace(b"[codec-service]",b"[text-service]") for x in self.lines]
        self.assertFalse(c.check(b"\n".join(old)+b"\n",0)[0])
        bad=self.lines.copy()
        i=next(i for i,x in enumerate(bad) if x.startswith(b"[codec-service] DECODE 1 "))
        bad[i]=bad[i].replace(b"DECODE 1 ",b"DECODE 2 ")
        self.assertFalse(c.check(b"\n".join(bad)+b"\n",0)[0])
if __name__=="__main__":unittest.main()
