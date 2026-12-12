"""Consumer smoke test for `hun --json` (schema v1).

Runs the release binary (or debug fallback) against the verified examples
and asserts the JSON contract a host program would rely on:
ok / reject / compile_error outcomes, motors map, exit codes unchanged.
No third-party packages: stdlib only.

Usage: .venv\\Scripts\\python examples\\json_consumer.py
"""
import json, os, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = next(
    (p for p in [os.path.join(ROOT, "target", "release", "hun-interp.exe"),
                 os.path.join(ROOT, "target", "release", "hun-interp"),
                 os.path.join(ROOT, "target", "debug", "hun-interp.exe")]
     if os.path.exists(p)),
    None,
)
if EXE is None:
    raise SystemExit("hun-interp not built; run: cargo build --release")


def run(*args):
    p = subprocess.run([EXE, *args], capture_output=True, text=True)
    try:
        data = json.loads(p.stdout)
    except Exception as e:
        raise SystemExit(f"FAIL: stdout is not single JSON object: {p.stdout!r} ({e})")
    assert data["schema"] == 1, data
    return p.returncode, data


def check(name, cond, extra=""):
    print(("PASS " if cond else "FAIL ") + name, extra)
    if not cond:
        raise SystemExit(1)


rc, d = run(os.path.join(ROOT, "examples", "pick.hun"), "--rounds", "1",
            "--ai", "shoulder=0.5", "--json")
check("pick ok outcome", rc == 0 and d["outcome"] == "ok", str(d))
check("pick motor guarded", d["motors"].get("shoulder") == "0.50rad", str(d["motors"]))

rc, d = run(os.path.join(ROOT, "examples", "pick_phases.hun"), "--rounds", "1",
            "--ai", "shoulder=9.9", "--json")
check("reject outcome rc=3", rc == 3 and d["outcome"] == "reject" and d["rejects"] >= 1, str(d))

rc, d = run(os.path.join(ROOT, "examples", "bad_direct_ai.hun"), "--json")
check("compile_error rc=2", rc == 2 and d["outcome"] == "compile_error" and bool(d["error"]), str(d)[:200])

rc, d = run(os.path.join(ROOT, "examples", "hello.hun"), "--json")
check("hello lines", rc == 0 and d["lines"] == ["6.00J", "2.00m/s"], str(d))

print("JSON CONSUMER OK")
