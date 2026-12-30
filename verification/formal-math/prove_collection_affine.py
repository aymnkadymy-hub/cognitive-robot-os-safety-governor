"""Independent SMT models of bounded collection append and fixed modular arithmetic.

Derived from the selective review candidates, with explicit negative controls.
This is not a proof of any Rust implementation or robot behavior.
"""
import ctypes as C

lib = C.CDLL('libz3.so.4')
lib.Z3_get_full_version.restype = C.c_char_p
lib.Z3_mk_config.restype = C.c_void_p
lib.Z3_mk_context.argtypes = [C.c_void_p]
lib.Z3_mk_context.restype = C.c_void_p
lib.Z3_del_config.argtypes = [C.c_void_p]
lib.Z3_del_context.argtypes = [C.c_void_p]
lib.Z3_eval_smtlib2_string.argtypes = [C.c_void_p, C.c_char_p]
lib.Z3_eval_smtlib2_string.restype = C.c_char_p

def check(label, formula, expected):
    cfg = lib.Z3_mk_config()
    ctx = lib.Z3_mk_context(cfg)
    lib.Z3_del_config(cfg)
    try:
        result = lib.Z3_eval_smtlib2_string(ctx, formula.encode()).decode().strip()
    finally:
        lib.Z3_del_context(ctx)
    print(label, repr(result))
    if not result.splitlines() or result.splitlines()[0] != expected:
        raise AssertionError((label, result))

print('Z3 version', lib.Z3_get_full_version().decode())
base = '''
(set-option :timeout 10000)
(declare-const C Int)
(declare-const n Int)
(declare-const i Int)
(declare-const x Int)
(declare-const a (Array Int Int))
(assert (and (>= C 0) (>= n 0) (<= n C)))
(define-fun next_n () Int (ite (< n C) (+ n 1) n))
(define-fun next_a () (Array Int Int) (ite (< n C) (store a n x) a))
'''
def check_collection(label, violation, expected='unsat'):
    check(label, base + '(assert ' + violation + ')\n(check-sat)' +
          ('\n(get-value (C n i))' if expected == 'sat' else ''), expected)

check_collection('capacity', '(or (< next_n 0) (> next_n C))')
check_collection('prefix', '(and (<= 0 i) (< i n) (not (= (select next_a i) (select a i))))')
check_collection('full_noop', '(and (= n C) (or (not (= next_n n)) (not (= next_a a))))')
check_collection('append_value', '(and (< n C) (or (not (= next_n (+ n 1))) (not (= (select next_a n) x))))')
check_collection('missing_full_guard_negative', '(and (= n C) (> (+ n 1) C))', 'sat')
check_collection('reachable_room_precondition', '(< n C)', 'sat')
check_collection('reachable_full_precondition', '(= n C)', 'sat')
# Independent deliberately weakened models show why preservation and storing matter.
check_collection('prefix_corruption_negative', '(and (< n C) (<= 0 i) (< i n) (not (= (select (store a i (+ (select a i) 1)) i) (select a i))))', 'sat')
check_collection('missing_append_store_negative', '(and (< n C) (not (= (select a n) x)))', 'sat')

lcg = '''
(set-option :timeout 15000)
(declare-const s (_ BitVec 64))
(define-fun step64 () (_ BitVec 64) (bvadd (bvmul s (_ bv6364136223846793005 64)) (_ bv1442695040888963407 64)))
(define-fun wide128 () (_ BitVec 128) (bvadd (bvmul ((_ zero_extend 64) s) (_ bv6364136223846793005 128)) (_ bv1442695040888963407 128)))
(define-fun reduced () (_ BitVec 64) ((_ extract 63 0) wide128))
'''
check('LCG_u64_step_equivalence', lcg + '(assert (not (= step64 reduced)))\n(check-sat)', 'unsat')
check('LCG_off_by_one_negative', lcg + '(assert (not (= step64 (bvadd reduced (_ bv1 64)))))\n(check-sat)\n(get-value (s step64 reduced))', 'sat')
print('Five abstract obligations and six SAT controls matched.')
