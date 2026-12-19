"""C ABI consumer smoke test for HUN (ctypes, stdlib only).

Loads the cdylib built by `cargo build --release`, calls hun_run_json
exactly as a C host would, and asserts schema-v1 outcomes for the
verified examples. Every string hun_run_json returns is released with
hun_free_string, as a C host must do. Also exercises the exit-code mapping.

Usage: .venv\\Scripts\\python examples\\c_abi_consumer.py
"""
import ctypes, json, os, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CANDIDATES = [
    os.path.join(ROOT, "target", "release", "hun_interp.dll"),
    os.path.join(ROOT, "target", "release", "libhun_interp.so"),
    os.path.join(ROOT, "target", "release", "libhun_interp.dylib"),
]
lib_path = next((p for p in CANDIDATES if os.path.exists(p)), None)
if lib_path is None:
    raise SystemExit(f"cdylib not built; run: cargo build --release (looked in {CANDIDATES})")

lib = ctypes.CDLL(lib_path)
# c_void_p, not c_char_p: ctypes would copy a c_char_p result into a
# Python bytes object and drop the pointer, so it could never be freed.
lib.hun_run_json.restype = ctypes.c_void_p
lib.hun_run_json.argtypes = [ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_char_p]
lib.hun_free_string.argtypes = [ctypes.c_void_p]
lib.hun_exit_code_for_outcome.restype = ctypes.c_int
lib.hun_exit_code_for_outcome.argtypes = [ctypes.c_char_p]


def run(src_path: str, rounds: int, ai_kv: str | None):
    src = open(src_path, encoding="utf-8").read()
    ai_b = ai_kv.encode() if ai_kv else None
    ptr = lib.hun_run_json(src.encode(), rounds, ai_b, None)
    assert ptr, "hun_run_json returned NULL"
    try:
        text = ctypes.string_at(ptr).decode()
    finally:
        lib.hun_free_string(ptr)
    return json.loads(text)


def check(name, cond, extra=""):
    print(("PASS " if cond else "FAIL ") + name, extra)
    if not cond:
        raise SystemExit(1)


d = run(os.path.join(ROOT, "examples", "pick.hun"), 1, "shoulder=0.5")
check("c-abi pick ok", d["outcome"] == "ok" and d["motors"].get("shoulder") == "0.50rad", str(d))
check("exit code map ok", lib.hun_exit_code_for_outcome(b"ok") == 0)
check("exit code map reject", lib.hun_exit_code_for_outcome(b"reject") == 3)
check("exit code map unknown", lib.hun_exit_code_for_outcome(b"nope") == 64)
check("exit code map null", lib.hun_exit_code_for_outcome(None) == 64)

d = run(os.path.join(ROOT, "examples", "pick_phases.hun"), 1, "shoulder=9.9")
check("c-abi reject", d["outcome"] == "reject" and d["rejects"] >= 1, str(d)[:200])

d = run(os.path.join(ROOT, "examples", "bad_direct_ai.hun"), 1, None)
check("c-abi compile_error", d["outcome"] == "compile_error" and bool(d["error"]), str(d)[:200])

print("C ABI CONSUMER OK")
