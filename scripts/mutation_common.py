"""Shared measuring code for mutation_smoke.py and evolution_loop.py.

A mutation counts as KILLED only when a test really fails because of it:

* The scratch copy holds every file git knows about, not a hand-kept list
  of folders, so a new folder cannot silently break the build.
* The same copy with NO mutation is measured too (the baseline). If it
  does not pass, every other verdict is meaningless and the run is void.
* A tree that does not build is MUTATION-BROKEN, never KILLED.
* A failing test file is run a second time, and only a test that fails both
  times is a kill. Some tests measure wall-clock time and can fail once on a
  busy machine.

Std-only. Needs `git` and `cargo` on PATH.
"""
import concurrent.futures
import json
import os
import pathlib
import shutil
import subprocess
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
SCRATCH = ROOT / "tmp-probes"  # gitignored
TEST_TIMEOUT_S = 600

KILLED = "KILLED"            # a test fails because of the mutation
SURVIVED = "SURVIVED"        # every test passes: a coverage hole
BROKEN = "MUTATION-BROKEN"   # the mutated tree does not compile
TIMEOUT = "TIMEOUT"          # a test file never finished; not a kill


def find_cargo():
    local = ROOT / ".cargo" / "bin" / "cargo.exe"
    found = str(local) if local.exists() else shutil.which("cargo")
    if not found:
        raise SystemExit("cargo not found (looked in the project's .cargo and on PATH)")
    return found


def read_source(rel):
    return (ROOT / rel).read_text(encoding="utf-8")


def stale_patterns(mutations):
    """Problems that would stop a mutation from being applied as written.

    `mutations` maps a name to [(file, old, new)] or [(file, old, new, n)],
    where n is how many times `old` must occur (default 1)."""
    out = []
    for name, edits in mutations.items():
        for rel, old, _new, *n in edits:
            want, got = (n[0] if n else 1), read_source(rel).count(old)
            if got != want:
                out.append(f"{name}: pattern occurs {got}x in {rel}, expected {want}x: {old[:70]!r}")
    return out


def _copy_tree(work):
    files = subprocess.run(["git", "ls-files", "-co", "--exclude-standard", "-z"],
                           cwd=ROOT, capture_output=True, check=True).stdout
    for rel in filter(None, files.decode("utf-8").split("\0")):
        src = ROOT / rel
        if src.is_file():  # a tracked file may be deleted in the working tree
            dst = work / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dst)


def _env(tmp, build_jobs):
    env = {k: v for k, v in os.environ.items() if k not in ("RUST_MIN_STACK", "CARGO_TARGET_DIR")}
    if (ROOT / ".cargo").is_dir() and (ROOT / ".rustup").is_dir():
        env["CARGO_HOME"], env["RUSTUP_HOME"] = str(ROOT / ".cargo"), str(ROOT / ".rustup")
    env["CARGO_BUILD_JOBS"] = str(build_jobs)
    # Own temp dir, so trees measured at the same time cannot share files.
    # It stays outside target/: cargo writes CACHEDIR.TAG, which some tests
    # look for, only when it creates target/ itself.
    env["TMP"] = env["TEMP"] = env["TMPDIR"] = str(tmp)
    return env


def _failed_tests(text):
    """Names listed under the last `failures:` heading of a test run."""
    if "\nfailures:\n" not in text:
        return set()
    names = set()
    for line in text.rsplit("\nfailures:\n", 1)[1].splitlines():
        if line.startswith("    "):
            names.add(line.strip())
        elif line.strip():
            break
    return names


def _start(cmd, work, env, log):
    with open(log, "wb") as f:
        return subprocess.Popen(cmd, cwd=work, env=env, stdout=f, stderr=subprocess.STDOUT)


def _failures(rc, log):
    text = log.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n")
    return _failed_tests(text) or {f"(test process ended with code {rc})"}


def _run_tests(targets, work, env, workers, logs):
    """Run test files side by side; stop at the first confirmed failure."""
    waiting, running = list(targets), {}
    try:
        while waiting or running:
            while waiting and len(running) < workers:
                name, cmd = waiting.pop(0)
                log = logs / f"{len(waiting)}.log"
                running[name] = (_start(cmd, work, env, log), cmd, log, time.monotonic())
            time.sleep(0.05)
            for name, (proc, cmd, log, t0) in list(running.items()):
                if proc.poll() is None:
                    if time.monotonic() - t0 > TEST_TIMEOUT_S:
                        return TIMEOUT, [name]
                    continue
                del running[name]
                if proc.returncode == 0:
                    continue
                first = _failures(proc.returncode, log)
                again = _start(cmd, work, env, log)
                try:
                    rc = again.wait(TEST_TIMEOUT_S)
                except subprocess.TimeoutExpired:
                    again.kill()
                    return TIMEOUT, [name]
                both = first & _failures(rc, log) if rc else set()
                if both:
                    shutil.copy2(log, logs / "failed.log")
                    return KILLED, sorted(f"{name}: {t}" for t in both)
                print(f"  note: {name} failed once and not again, not counted: {sorted(first)}", flush=True)
        return SURVIVED, []
    finally:
        for proc, *_ in running.values():
            proc.kill()
            proc.wait()


def measure(name, edits, cargo, scratch, build_jobs, workers):
    """Verdict for one tree: (verdict, evidence lines). No edits = baseline."""
    base = pathlib.Path(scratch) / name
    work, tmp = base / "repo", base / "tmp"
    try:
        tmp.mkdir(parents=True)
        _copy_tree(work)
        for rel, old, new, *_ in edits:
            text = (work / rel).read_text(encoding="utf-8")
            (work / rel).write_text(text.replace(old, new), encoding="utf-8")
        env = _env(tmp, build_jobs)
        b = subprocess.run([cargo, "test", "--release", "--no-run", "--message-format=json-diagnostic-short"],
                           cwd=work, env=env, capture_output=True, text=True,
                           encoding="utf-8", errors="replace")
        if b.returncode != 0:
            return BROKEN, [ln for ln in (b.stdout + b.stderr).splitlines()
                            if ln.startswith("error")][:3] or b.stderr.splitlines()[-3:]
        targets = []
        for line in b.stdout.splitlines():
            m = json.loads(line) if line.startswith("{") else {}
            if m.get("reason") == "compiler-artifact" and m.get("executable") and m["profile"]["test"]:
                targets.append((f"{m['target']['kind'][0]} {m['target']['name']}", [m["executable"], "--quiet"]))
        if not targets:
            return BROKEN, ["cargo built no test files"]
        targets.append(("doc tests", [cargo, "test", "--release", "--quiet", "--doc"]))
        verdict, why = _run_tests(targets, work, env, workers, base)
        if not edits and verdict == KILLED:
            shutil.copy2(base / "failed.log", SCRATCH / "baseline-failure.log")
            why.append("full output: tmp-probes/baseline-failure.log")
        return verdict, why
    finally:
        shutil.rmtree(base, ignore_errors=True)


def run_all(mutations, jobs, on_result):
    """Measure the baseline and every mutation, `jobs` trees at a time.

    Returns {name: (verdict, evidence)}, or None when the run is void."""
    stale = stale_patterns(mutations)
    if stale:
        print("VOID: the source changed and these mutations no longer apply. Update them first:")
        print("\n".join(f"  {s}" for s in stale))
        return None
    cargo, cpus = find_cargo(), os.cpu_count() or 4
    build_jobs, workers = max(1, cpus // jobs), max(2, cpus // (2 * jobs))
    SCRATCH.mkdir(exist_ok=True)
    results = {}
    with tempfile.TemporaryDirectory(dir=SCRATCH, prefix="mut-", ignore_cleanup_errors=True) as td, \
            concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        def go(name, edits):
            return measure(name, edits, cargo, td, build_jobs, workers)
        base = pool.submit(go, "_baseline", [])
        futures = {name: pool.submit(go, name, edits) for name, edits in mutations.items()}
        verdict, why = base.result()
        if verdict != SURVIVED:
            pool.shutdown(wait=True, cancel_futures=True)
            print(f"VOID: the copy with no mutation does not pass ({verdict}), so no verdict would mean anything:")
            print("\n".join(f"  {w}" for w in why))
            return None
        print("baseline (no mutation): all tests pass", flush=True)
        for name, fut in futures.items():
            results[name] = fut.result()
            on_result(name, *results[name])
    return results
