"""Symbolic checks of an ordinary 32-bit little-endian code.

For abstract mathematical models only, not a source refinement proof.
"""
import ctypes as C

lib = C.CDLL("libz3.so.4")
lib.Z3_get_full_version.restype = C.c_char_p
lib.Z3_mk_config.restype = C.c_void_p
lib.Z3_mk_context.argtypes = [C.c_void_p]
lib.Z3_mk_context.restype = C.c_void_p
lib.Z3_del_config.argtypes = [C.c_void_p]
lib.Z3_del_context.argtypes = [C.c_void_p]
lib.Z3_eval_smtlib2_string.argtypes = [C.c_void_p, C.c_char_p]
lib.Z3_eval_smtlib2_string.restype = C.c_char_p


def check(label, context, query, expected):
    cfg = lib.Z3_mk_config()
    ctx = lib.Z3_mk_context(cfg)
    lib.Z3_del_config(cfg)
    try:
        result = lib.Z3_eval_smtlib2_string(ctx, (context + query).encode()).decode().strip()
    finally:
        lib.Z3_del_context(ctx)
    if not result.splitlines() or result.splitlines()[0] != expected:
        raise RuntimeError(f"{label}: expected {expected}, got {result!r}")
    print(label, repr(result))

print("Z3", lib.Z3_get_full_version().decode())
common = """
(set-option :timeout 12000)
(declare-const x (_ BitVec 32))
(declare-const y (_ BitVec 32))
(define-fun same_low24 () Bool (= ((_ extract 23 0) x) ((_ extract 23 0) y)))
(define-fun same_high8 () Bool (= ((_ extract 31 24) x) ((_ extract 31 24) y)))
"""
check("LE32_bitvector_injective", common, """
(assert (and same_low24 same_high8 (not (= x y))))
(check-sat)
""", "unsat")
check("omitted_byte_collision", common, """
(assert (and same_low24 (not (= x y))))
(check-sat)
(get-value (x y))
""", "sat")
int_context = """
(set-option :timeout 12000)
(declare-const x Int)
(declare-const y Int)
(assert (and (<= 0 x) (< x 4294967296) (<= 0 y) (< y 4294967296)))
(define-fun b0 ((n Int)) Int (mod n 256))
(define-fun b1 ((n Int)) Int (mod (div n 256) 256))
(define-fun b2 ((n Int)) Int (mod (div n 65536) 256))
(define-fun b3 ((n Int)) Int (div n 16777216))
"""
check("LE32_integer_injective", int_context, """
(assert (and (= (b0 x) (b0 y)) (= (b1 x) (b1 y))
             (= (b2 x) (b2 y)) (= (b3 x) (b3 y)) (not (= x y))))
(check-sat)
""", "unsat")
check("integer_omitted_byte_collision", int_context, """
(assert (and (= (b0 x) (b0 y)) (= (b1 x) (b1 y))
             (= (b2 x) (b2 y)) (not (= x y))))
(check-sat)
(get-value (x y))
""", "sat")
print("Two injectivity obligations and two collision controls matched.")
