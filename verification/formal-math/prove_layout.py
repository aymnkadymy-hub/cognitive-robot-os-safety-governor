"""SMT-check the ordinary serialized-record length arithmetic, not the entire decoder."""
from prove import check
from pathlib import Path
import hashlib
source = Path(__file__).resolve().parents[2] / "sim/sil-coverage/src/main.rs"
digest = hashlib.sha256(source.read_bytes()).hexdigest()
print("Reviewed decoder source SHA256", digest)
assert digest == "63a102a9acde6d1aadf4a78e2ba16f4348ce46a136c8907c9f4bc2595be0ee5b"
base = '''
(set-option :timeout 12000)
(declare-const count Int)
(declare-const i Int)
(declare-const off Int)
(declare-const head Int)
(declare-const stride Int)
(declare-const length Int)
(assert (or (and (= head 4) (= stride 20)) (and (= head 8) (= stride 24))))
(assert (and (<= 0 count) (<= count 512)))
(assert (= length (+ head (* count stride))))
(assert (and (<= 0 i) (< i count)))
(assert (or (= off 0) (= off 4) (= off 8) (= off 12)))
(define-fun fieldStart () Int (+ head (* i stride) off))
(define-fun fieldEnd () Int (+ fieldStart 4))
'''
size_base = base.replace('(assert (and (<= 0 i) (< i count)))', '')
check('header_and_length_within_u32', size_base + '(assert (or (< length head) (> length 4294967295)))\n(check-sat)', 'unsat')
check('empty_layout_reachable', size_base + '(assert (= count 0))\n(check-sat)\n(get-value (count head stride length))', 'sat')
check('record_field_bounds',base+'(assert (or (< fieldStart head) (> fieldEnd length)))\n(check-sat)','unsat')
check('field_within_record', base+'(assert (or (< fieldStart (+ head (* i stride))) (> fieldEnd (+ head (* (+ i 1) stride)))))\n(check-sat)','unsat')
check('record_nonvacuous',base+'(assert (and (= head 8) (= count 512) (= i 511) (= off 12)))\n(check-sat)\n(get-value (count i off length fieldStart fieldEnd))','sat')
# Negative control: truncate one byte before a modeled last-field end and remove the exact-length guard.
check('missing_exact_length_guard_negative',base.replace('(assert (= length (+ head (* count stride))))','(assert (= length (- (+ head (* count stride) off 4) stride 1)))')+'(assert (> fieldEnd length))\n(check-sat)\n(get-value (count head stride i off length fieldEnd))','sat')
print('LAYOUT MODEL CHECKS MATCH')
