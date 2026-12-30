"""Independent mathematical model of little-endian four-byte encoding.
Not a proof of a Rust implementation, decoder integration, or robot behavior.

Run: python3 verification/formal-math/prove_le32.py (libz3.so.4 required).
Observed with Z3 4.13.3.0 on 30 December 2026: three UNSAT obligations,
two SAT controls, identical results on two runs. The reverse-byte-order
control admits x=16777216, reconstructed=16777216, reversed=1.
This script does not alter historical results or establish source refinement.
"""
import ctypes as C
lib=C.CDLL("libz3.so.4")
lib.Z3_get_full_version.restype=C.c_char_p
lib.Z3_mk_config.restype=C.c_void_p
lib.Z3_mk_context.argtypes=[C.c_void_p]
lib.Z3_mk_context.restype=C.c_void_p
lib.Z3_del_config.argtypes=[C.c_void_p]
lib.Z3_del_context.argtypes=[C.c_void_p]
lib.Z3_eval_smtlib2_string.argtypes=[C.c_void_p,C.c_char_p]
lib.Z3_eval_smtlib2_string.restype=C.c_char_p

def check(label, text, expected):
    config=lib.Z3_mk_config()
    ctx=lib.Z3_mk_context(config)
    lib.Z3_del_config(config)
    try:
        result=lib.Z3_eval_smtlib2_string(ctx,text.encode()).decode().strip()
    finally:
        lib.Z3_del_context(ctx)
    if not result.splitlines() or result.splitlines()[0] != expected:
        raise RuntimeError(f"{label}: expected {expected}, got {result!r}")
    print(label,repr(result))

print("Z3",lib.Z3_get_full_version().decode())
base="""
(set-option :timeout 12000)
(declare-const x Int)
(assert (and (<= 0 x) (< x 4294967296)))
(define-fun b0 () Int (mod x 256))
(define-fun b1 () Int (mod (div x 256) 256))
(define-fun b2 () Int (mod (div x 65536) 256))
(define-fun b3 () Int (div x 16777216))
(define-fun reconstructed () Int (+ b0 (* 256 b1) (* 65536 b2) (* 16777216 b3)))
(define-fun reversed () Int (+ b3 (* 256 b2) (* 65536 b1) (* 16777216 b0)))
"""
check("range_of_each_byte",base+"(assert (or (< b0 0) (> b0 255) (< b1 0) (> b1 255) (< b2 0) (> b2 255) (< b3 0) (> b3 255)))\n(check-sat)","unsat")
check("integer_roundtrip",base+"(assert (not (= x reconstructed)))\n(check-sat)","unsat")
check("boundary_reachable",base+"(assert (= x 4294967295))\n(check-sat)\n(get-value (x b0 b1 b2 b3))","sat")
check("reverse_order_negative_control",base+"(assert (not (= reconstructed reversed)))\n(check-sat)\n(get-value (x reconstructed reversed))","sat")
bv="""
(set-option :timeout 12000)
(declare-const x (_ BitVec 32))
(define-fun encoded0 () (_ BitVec 8) ((_ extract 7 0) x))
(define-fun encoded1 () (_ BitVec 8) ((_ extract 15 8) x))
(define-fun encoded2 () (_ BitVec 8) ((_ extract 23 16) x))
(define-fun encoded3 () (_ BitVec 8) ((_ extract 31 24) x))
(define-fun decoded () (_ BitVec 32)
(bvor ((_ zero_extend 24) encoded0)
 (bvor (bvshl ((_ zero_extend 24) encoded1) #x00000008)
  (bvor (bvshl ((_ zero_extend 24) encoded2) #x00000010)
        (bvshl ((_ zero_extend 24) encoded3) #x00000018)))))
"""
check("bitvector_roundtrip",bv+"(assert (not (= x decoded)))\n(check-sat)","unsat")
print("All three bounded-domain mathematical properties matched; two SAT controls matched.")
