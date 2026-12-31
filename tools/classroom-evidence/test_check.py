"""Synthetic startup/provenance mismatch controls; no virtual machine execution."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
import check as c


def raw_lines():
    return [c.MARKERS['kernel_userspace'][0], c.MARKERS['guard_online'][0], c.MARKERS['body_online'][0], c.MARKERS['loop_started'][0] + b' 1 cycle', c.MARKERS['brain_online'][0], c.MARKERS['completion'][0], c.MARKERS['reported_cycles'][0] + b'1', c.PASS + b' synthetic outcome', b'qemu-system-aarch64: terminating on signal 15 from pid 123 (timeout)']


def make_raw(rows=None):
    return b'\r\n'.join(raw_lines() if rows is None else rows) + b'\r\n'


def receipt(raw, **changes):
    d = {'scope': c.SCOPE, 'process_exit_code':124,'timeout_after_report_possible':True,'raw_serial_bytes':len(raw),'markers_found':dict.fromkeys(c.MARKERS,True),'markers_ordered':True,'fault_observed':False,'reported_outcome':'pass_reported','observed_completion':True}
    d.update(changes)
    return json.dumps(d).encode()


def artifact(root, raw=None):
    raw = make_raw() if raw is None else raw
    r = receipt(raw)
    (root/'serial.raw.log').write_bytes(raw)
    (root/'virtual-boot-receipt.json').write_bytes(r)
    data={
        'source-revisions.txt':'\n'.join(c.SOURCE_REVISIONS)+'\n',
        'input-hashes.log':'\n'.join(f'{p}: OK' for p in c.SOURCE_HASHES)+'\n',
        'source-changed-files.txt':'\n'.join(sorted(p for p in c.SOURCE_HASHES if p.endswith('Cargo.lock')))+'\n',
        'image-sha256.txt':f'{c.IMAGE_HASH}  loader.img\n',
        'pd-sha256.txt':''.join(f'{v}  {k}\n' for k,v in c.PD_HASHES.items()),
        'sdk-hash-check.log':'sdk.tar.gz: OK\nsdk.tar.gz.asc: OK\n',
        'sdk-signature.status':f'[GNUPG:] KEYEXPIRED 200\n[GNUPG:] EXPKEYSIG example\n[GNUPG:] VALIDSIG {c.SDK_PRIMARY} 1970-01-01 100 0 4 0 1 10 00 {c.SDK_PRIMARY}\n',
        'upstream-source-hash.log':'/synthetic/rust-sel4.tar.gz: OK\n',
        'rustc.txt':f'commit-hash: {c.RUST_COMMIT}\n',
        'qemu.txt':'QEMU emulator version 10.2.1 (synthetic fixture)\n',
    }
    for p in ('memory','guard','actuation'):
        data[f'{p}-readelf.txt']='  Class: ELF64\n  Type: EXEC (Executable file)\n  Machine: AArch64\n'
    for p,value in data.items(): (root/p).write_text(value)
    return c.Attempt(9, 99, c.sha(raw), c.sha(r))


class EvidenceTests(unittest.TestCase):
    def test_actual_supported_partial_order(self):
        raw=make_raw(); result=c.check_serial(raw,receipt(raw));self.assertEqual(result['reported_outcome'],'pass_reported')
        # Brain may become online after loop-start, exactly as live recorded trace.
        self.assertTrue(result['observed_completion'])

    def test_missing_duplicate_wrong_order_fault_and_partial_lines(self):
        base=raw_lines()
        controls=[base[:-3]+base[-2:], base+[base[0]], [base[1],base[0],*base[2:]], [*base[:-1],b'VM fault',base[-1]], [*base[:-1],c.FALL,base[-1]], [*base[:-1],b'not a timeout'], [base[0]+b' spoof',*base[1:]]]
        for rows in controls:
            with self.subTest(rows=len(rows)), self.assertRaises(c.EvidenceError):
                raw=make_raw(rows); c.check_serial(raw,receipt(raw))
        raw=make_raw()[:-2]
        with self.assertRaises(c.EvidenceError): c.check_serial(raw,receipt(raw))

    def test_receipt_cannot_forge_success_or_scope(self):
        raw=make_raw()
        for changes in [{'scope':'other'}, {'raw_serial_bytes':1},{'process_exit_code':True},{'process_exit_code':137},{'timeout_after_report_possible':False},{'markers_ordered':False},{'observed_completion':False},{'reported_outcome':'pole_fell_reported'},{'markers_found':dict.fromkeys(c.MARKERS,1)}]:
            with self.subTest(changes=changes), self.assertRaises(c.EvidenceError): c.check_serial(raw,receipt(raw,**changes))
        dup=receipt(raw)[:-1]+b',"observed_completion":true}'
        with self.assertRaises(c.EvidenceError): c.check_serial(raw,dup)

    def test_recorded_bundle_checks_and_stale_attempt(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp); spec=artifact(root);r=c.verify(root,spec)
            self.assertTrue(r['key_expiry_recorded']);self.assertFalse(r['optional_image_bytes_checked'])
            changed=make_raw([*raw_lines()[:-1],b'qemu-system-aarch64: terminating on signal 15 from pid 999 (timeout)'])
            self.assertEqual(len(changed),len(make_raw()))
            (root/'serial.raw.log').write_bytes(changed)
            with self.assertRaisesRegex(c.EvidenceError,'selected attempt'): c.verify(root,spec)

    def test_wrong_revision_image_pd_config_and_signature_records(self):
        replacements={'source-revisions.txt':'wrong\n', 'input-hashes.log':'kernel/reflex-hw.system: OK\n', 'source-changed-files.txt':'unexpected\n', 'image-sha256.txt':f'{"1"*64}  loader.img\n', 'pd-sha256.txt':f'{"1"*64}  microkit-memory-pd.elf\n', 'sdk-hash-check.log':'sdk.tar.gz: FAILED\n', 'sdk-signature.status':'[GNUPG:] BADSIG fake\n', 'upstream-source-hash.log':'wrong\n', 'rustc.txt':'commit-hash: wrong\n', 'qemu.txt':'QEMU emulator version 0\n', 'guard-readelf.txt':'Machine: x86-64\n'}
        for name,value in replacements.items():
            with self.subTest(name=name), tempfile.TemporaryDirectory() as tmp:
                root=Path(tmp);spec=artifact(root);(root/name).write_text(value)
                with self.assertRaises(c.EvidenceError):c.verify(root,spec)

    def test_optional_exact_source_and_image_bytes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);source=root/'source';source.mkdir();content={p:('synthetic input '+p).encode() for p in c.SOURCE_HASHES}
            for p,data in content.items():
                f=source/p;f.parent.mkdir(parents=True,exist_ok=True);f.write_bytes(data)
            image=root/'image';image.write_bytes(b'synthetic virtual image')
            with patch.object(c,'SOURCE_HASHES',{p:c.sha(data) for p,data in content.items()}),patch.object(c,'IMAGE_HASH',c.sha(image.read_bytes())):
                spec=artifact(root);self.assertTrue(c.verify(root,spec,source,image)['optional_image_bytes_checked'])
                f=source/'kernel/reflex.system';old=f.read_bytes();f.write_bytes(old+b'x')
                with self.assertRaisesRegex(c.EvidenceError,'source input bytes'):c.verify(root,spec,source,image)
                f.write_bytes(old);image.write_bytes(b'wrong')
                with self.assertRaisesRegex(c.EvidenceError,'image bytes'):c.verify(root,spec,source,image)

    def test_expired_before_signature_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);spec=artifact(root);p=root/'sdk-signature.status';p.write_text(p.read_text().replace('KEYEXPIRED 200','KEYEXPIRED 50'))
            with self.assertRaisesRegex(c.EvidenceError,'before key expiry'):c.verify(root,spec)

    def test_oversize_and_symlink(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);spec=artifact(root);p=root/'serial.raw.log';p.write_bytes(b'x'*(c.MAX_TEXT+1))
            with self.assertRaises(c.EvidenceError):c.verify(root,spec)
            p.unlink();p.symlink_to(root/'virtual-boot-receipt.json')
            with self.assertRaises(c.EvidenceError):c.verify(root,spec)

if __name__=='__main__': unittest.main()
