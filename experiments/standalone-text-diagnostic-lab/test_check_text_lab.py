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
        for event in [b"fault",b"[text-service] INIT_FAIL",b"[text-client] BAD_REPLY_COUNT 3"]:
            self.assertFalse(c.check(b"\n".join(self.lines+[event])+b"\n",0)[0])
        self.assertFalse(c.check(b"\n".join(self.lines),0)[0])
        self.assertFalse(c.check(b"\n".join(self.lines)+b"\n",124)[0])
        self.assertFalse(c.check(b"\n".join(self.lines)+b"\n",137)[0])
    def test_one_role_only(self):
        for role in [b"[text-service]",b"[text-client]"]:
            self.assertFalse(c.check(b"\n".join(x for x in self.lines if not x.startswith(role))+b"\n",0)[0])
if __name__=="__main__":unittest.main()
