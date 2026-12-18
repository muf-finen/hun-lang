"""Reproducible HUN benchmarks (issue #53). Std-only Python 3, no network.

Runs two layers and records the machine they ran on:

1. In-process micro-benchmarks: `cargo bench --bench hun_bench`
   (benches/hun_bench.rs): compile gate, one control round on the
   interpreter, Session step, C ABI step, session open/close, stateless
   run_source, thread spawn, long sensor dropout.
2. Process-level timings of the shipped binary: `--check`, a 1-round run,
   a long run (rounds/s), and the same program transpiled with
   `--compile` + `rustc -O`, plus peak RSS of the long runs (Linux).

Usage (from the repo root):
    python3 scripts/bench.py                 # full run (about 40 s on the machine in docs/BENCHMARKS.md)
    python3 scripts/bench.py --quick         # smaller samples, faster
    python3 scripts/bench.py --out FILE.json # default: _internal/bench/bench-<utc>.json

Results are measurements of this code on this machine and OS. They are
not real-time guarantees (SAFETY_CONTRACT N4). Compare numbers only
between runs on the same machine.
"""
import argparse
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.path.join(ROOT, "target", "release", "hun-interp" + (".exe" if os.name == "nt" else ""))

# program, CLI inputs that keep every round on the normal path
PROGRAMS = [
    ("pick", "examples/pick.hun", ["--sensor", "force0=1", "--ai", "shoulder=0.4"]),
    ("mujoco_pick3", "examples/mujoco_pick3.hun",
     ["--sensor", "force0=1", "--ai", "base=0.3", "--ai", "shoulder=0.4", "--ai", "elbow=-0.2", "--ai", "grip=0.02"]),
    ("arm3_sensor", "benches/programs/arm3_sensor.hun",
     ["--sensor", "cmd_base=0.1", "--sensor", "cmd_shoulder=0.3", "--sensor", "cmd_elbow=-0.2", "--sensor", "force0=1"]),
]


def sh(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, text=True, cwd=ROOT, **kw)


def first_line(cmd):
    try:
        r = sh(cmd)
        return (r.stdout or r.stderr).strip().splitlines()[0]
    except Exception as e:  # tool missing: record, don't fail
        return f"UNKNOWN ({e.__class__.__name__})"


def machine():
    cpu = platform.processor() or "UNKNOWN"
    if os.path.exists("/proc/cpuinfo"):
        with open("/proc/cpuinfo") as f:
            for line in f:
                if line.startswith("model name"):
                    cpu = line.split(":", 1)[1].strip()
                    break
    elif sys.platform == "darwin":
        cpu = first_line(["sysctl", "-n", "machdep.cpu.brand_string"])
    gov = "UNKNOWN"
    p = "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"
    if os.path.exists(p):
        with open(p) as f:
            gov = f.read().strip()
    mem = "UNKNOWN"
    if os.path.exists("/proc/meminfo"):
        with open("/proc/meminfo") as f:
            mem = f.readline().split(":", 1)[1].strip()
    return {
        "os": platform.platform(),
        "cpu": cpu,
        "logical_cpus": os.cpu_count(),
        "memory": mem,
        "cpu_governor": gov,
        "python": platform.python_version(),
        "rustc": first_line(["rustc", "-V"]),
        "cargo": first_line(["cargo", "-V"]),
        "hun": first_line([EXE, "--version"]),
        "git_commit": first_line(["git", "rev-parse", "HEAD"]),
        "git_dirty": bool(sh(["git", "status", "--porcelain", "--untracked-files=no"]).stdout.strip()),
        "load_avg": list(os.getloadavg()) if hasattr(os, "getloadavg") else "UNKNOWN",
    }


def _vm_hwm_kib(pid):
    try:
        with open(f"/proc/{pid}/status") as f:
            for line in f:
                if line.startswith("VmHWM:"):
                    return int(line.split()[1])
    except OSError:
        pass
    return None


def run_timed(cmd, sample_rss=False):
    """Wall time (s), peak RSS (KiB) and exit code of one child.

    Peak RSS is read from /proc/<pid>/status VmHWM while the child runs
    (Linux only, and only when sample_rss is set). It is NOT taken from
    getrusage: ru_maxrss of a child spawned from Python includes the
    Python image it was forked from (~11 MiB here), which hides the real
    footprint. A child that exits before the first sample reports None.
    """
    t0 = time.perf_counter()
    p = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, cwd=ROOT)
    hwm = None
    if sample_rss and os.path.exists(f"/proc/{p.pid}/status"):
        while p.poll() is None:
            v = _vm_hwm_kib(p.pid)
            if v is not None:
                hwm = v if hwm is None else max(hwm, v)
            time.sleep(0.002)
    rc = p.wait()
    return time.perf_counter() - t0, hwm, rc


def repeat(cmd, n, expect_rc=0, sample_rss=False):
    walls, rss = [], []
    for _ in range(n):
        w, r, rc = run_timed(cmd, sample_rss)
        if rc != expect_rc:
            raise SystemExit(f"bench: {' '.join(cmd)} exited {rc}, expected {expect_rc}")
        walls.append(w)
        if r is not None:
            rss.append(r)
    return {
        "runs": n,
        "median_ms": round(statistics.median(walls) * 1e3, 3),
        "min_ms": round(min(walls) * 1e3, 3),
        "max_ms": round(max(walls) * 1e3, 3),
        "peak_rss_kib": max(rss) if rss else None,
    }


def process_level(quick):
    reps = 5 if quick else 30
    # 100k: arm3_sensor uses up the one-shot fuel budget (MAX_FUEL, all
    # rounds of one run combined) a little past 100k rounds.
    long_rounds = 20_000 if quick else 100_000
    rustc = shutil.which(os.environ.get("HUN_RUSTC", "rustc"))
    out = {"repeats": reps, "long_rounds": long_rounds}
    tmp = tempfile.mkdtemp(prefix="hun-bench-")
    try:
        for name, path, inputs in PROGRAMS:
            r = {}
            r["check"] = repeat([EXE, path, "--check"], reps)
            r["run_1_round"] = repeat([EXE, path, "--rounds", "1"] + inputs, reps)
            long_run = repeat([EXE, path, "--rounds", str(long_rounds)] + inputs, 3, sample_rss=True)
            r["interp_long_run"] = long_run
            per = (long_run["median_ms"] - r["run_1_round"]["median_ms"]) / (long_rounds - 1)
            r["interp_us_per_round"] = round(per * 1e3, 3)
            if rustc:
                rs = os.path.join(tmp, f"{name}.rs")
                binp = os.path.join(tmp, name + (".exe" if os.name == "nt" else ""))
                r["transpile"] = repeat([EXE, path, "--compile", rs], reps)
                t0 = time.perf_counter()
                c = subprocess.run([rustc, "-O", rs, "-o", binp], capture_output=True, text=True)
                r["rustc_O_s"] = round(time.perf_counter() - t0, 2)
                if c.returncode != 0:
                    raise SystemExit(f"bench: rustc failed for {name}: {c.stderr[:400]}")
                # the compiled binary takes the program path as its first arg (ignored)
                r["compiled_run_1_round"] = repeat([binp, path, "--rounds", "1"] + inputs, reps)
                cl = repeat([binp, path, "--rounds", str(long_rounds)] + inputs, 3, sample_rss=True)
                r["compiled_long_run"] = cl
                cper = (cl["median_ms"] - r["compiled_run_1_round"]["median_ms"]) / (long_rounds - 1)
                r["compiled_us_per_round"] = round(cper * 1e3, 3)
                if cper > 0:
                    r["compiled_speedup_per_round"] = round(per / cper, 1)
            else:
                r["transpile"] = "SKIPPED (rustc not found)"
            out[name] = r
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--quick", action="store_true")
    ap.add_argument("--out")
    a = ap.parse_args()
    stamp = time.strftime("%Y%m%dT%H%M%SZ", time.gmtime())
    out_path = a.out or os.path.join(ROOT, "_internal", "bench", f"bench-{stamp}.json")
    os.makedirs(os.path.dirname(out_path), exist_ok=True)

    b = sh(["cargo", "build", "--release"])
    if b.returncode != 0:
        raise SystemExit("bench: cargo build --release failed\n" + b.stderr[-2000:])
    result = {"schema": 1, "utc": stamp, "quick": a.quick, "machine": machine()}

    micro_json = out_path + ".micro.json"
    cmd = ["cargo", "bench", "--bench", "hun_bench", "--", "--json", micro_json] + (["--quick"] if a.quick else [])
    print("running:", " ".join(cmd), flush=True)
    m = subprocess.run(cmd, cwd=ROOT, stderr=subprocess.DEVNULL)
    if m.returncode != 0:
        raise SystemExit("bench: cargo bench failed")
    with open(micro_json) as f:
        result["micro"] = json.load(f)
    os.remove(micro_json)

    print("running process-level timings...", flush=True)
    result["process"] = process_level(a.quick)

    with open(out_path, "w") as f:
        json.dump(result, f, indent=2)
    print(json.dumps(result["process"], indent=2))
    print("machine:", json.dumps(result["machine"]))
    print("wrote", out_path)


if __name__ == "__main__":
    main()
