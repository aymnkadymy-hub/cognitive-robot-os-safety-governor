"""Independent arithmetic model of splitting a nonnegative length into 8-wide chunks.

No source-to-model refinement, runtime, kernel or hardware property is claimed.
Run with Python 3 and libz3.so.4.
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

BASE = """
(set-option :timeout 12000)
(declare-const n Int)
(assert (and (<= 0 n) (<= n 18446744073709551615)))
(define-fun q () Int (div n 8))
(define-fun r () Int (mod n 8))
(define-fun full () Int (- n r))
"""
def check(label, query, expected):
    cfg = lib.Z3_mk_config()
    ctx = lib.Z3_mk_context(cfg)
    lib.Z3_del_config(cfg)
    try:
        result = lib.Z3_eval_smtlib2_string(ctx, (BASE + query).encode()).decode().strip()
    finally:
        lib.Z3_del_context(ctx)
    if not result.splitlines() or result.splitlines()[0] != expected:
        raise RuntimeError(f"{label}: expected {expected}, got {result!r}")
    print(label, repr(result))

print("Z3", lib.Z3_get_full_version().decode())
check("partition_bounds", """
(assert (or (< full 0) (> full n) (< r 0) (>= r 8) (not (= (+ full r) n)) (not (= full (* q 8)))))
(check-sat)
""", "unsat")
check("complete_chunk_index", """
(declare-const k Int)
(declare-const lane Int)
(assert (and (<= 0 k) (< k q) (<= 0 lane) (< lane 8)))
(define-fun idx () Int (+ (* 8 k) lane))
(assert (or (< idx 0) (>= idx full) (>= idx n)))
(check-sat)
""", "unsat")
check("tail_index", """
(declare-const t Int)
(assert (and (<= 0 t) (< t r)))
(define-fun idx () Int (+ full t))
(assert (or (< idx full) (>= idx n)))
(check-sat)
""", "unsat")
check("coverage_disjoint", """
(declare-const i Int)
(assert (and (<= 0 i) (< i n)))
(define-fun k () Int (div i 8))
(define-fun lane () Int (mod i 8))
(define-fun t () Int (- i full))
(define-fun whole () Bool (and (<= 0 k) (< k q) (<= 0 lane) (< lane 8) (= (+ (* k 8) lane) i)))
(define-fun tail () Bool (and (<= 0 t) (< t r) (= (+ full t) i)))
(assert (or (and whole tail) (not (or whole tail))))
(check-sat)
""", "unsat")
check("boundary_reachable", """
(assert (= n 18446744073709551615))
(check-sat)
(get-value (n full r))
""", "sat")
check("missing_chunk_bound_negative", """
(declare-const k Int)
(declare-const lane Int)
(assert (and (= n 8) (= k q) (<= 0 lane) (< lane 8)))
(define-fun idx () Int (+ (* 8 k) lane))
(assert (>= idx n))
(check-sat)
(get-value (n k lane idx))
""", "sat")
check("empty_boundary_reachable", """
(assert (= n 0))
(check-sat)
(get-value (n full r))
""", "sat")
check("missing_tail_bound_negative", """
(declare-const t Int)
(assert (and (= n 9) (= t r)))
(define-fun idx () Int (+ full t))
(assert (>= idx n))
(check-sat)
(get-value (n t idx))
""", "sat")
print("Four arithmetic obligations and four SAT controls matched.")
