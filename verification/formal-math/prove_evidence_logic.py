"""Propositional algebra for an evidence-label proposal, not an enforcement system.

Boolean atoms denote whether independently assessed evidence prerequisites hold.
The checker tests the consistency of the proposed label definitions; it does not
authenticate the evidence, prove the implementation, or validate a system.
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

from itertools import product

print("Z3", lib.Z3_get_full_version().decode())
context = """
(set-option :timeout 12000)
(declare-const R Bool)
(declare-const A Bool)
(declare-const M Bool)
(declare-const U Bool)
(declare-const C Bool)
(declare-const S Bool)
(declare-const L Bool)
(declare-const T Bool)
; R revision binding, A explicit assumptions, M mathematical model specified,
; U correct UNSAT status, C controls checked, S source correspondence proven,
; L relevant language semantics addressed, T sampled tests passed.
(define-fun model_proved () Bool (and R A M U C))
(define-fun source_proved () Bool (and model_proved S L))
"""
check("model_label_requires_each_premise", context, """
(assert (and model_proved (or (not R) (not A) (not M) (not U) (not C))))
(check-sat)
""", "unsat")
check("source_label_implies_model_and_correspondence", context, """
(assert (and source_proved (or (not model_proved) (not S) (not L))))
(check-sat)
""", "unsat")
check("tests_alone_do_not_imply_model_proof", context, """
(assert (and T (not model_proved)))
(check-sat)
(get-value (T R A M U C))
""", "sat")
check("weak_label_missing_controls", context, """
(assert (and R A M U (not C)))
(check-sat)
(get-value (R A M U C model_proved))
""", "sat")
# Independent exhaustive truth table over the eight Boolean atoms.
count = model_count = source_count = 0
for R, A, M, U, C, S, L, T in product((False, True), repeat=8):
    count += 1
    model = R and A and M and U and C
    source = model and S and L
    model_count += int(model)
    source_count += int(source)
    if source and not model:
        raise RuntimeError("source label contradicts model label")
    if model and not all((R, A, M, U, C)):
        raise RuntimeError("model label lacks premise")
if (count, model_count, source_count) != (256, 8, 2):
    raise RuntimeError("unexpected truth table counts")
print(f"Independent Boolean assignments: {count}; model label true: {model_count}; source label true: {source_count}.")
print("Two propositional consistency obligations and two SAT examples matched.")
