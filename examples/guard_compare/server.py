"""Pipe server that lets the Rust cube robot simulator drive a Python guard.

Measurement plumbing for issue #53, not part of any guard. One request per
line on stdin, one answer per line on stdout:

    S p1..p6            start from a pose        -> "ok" | "err <reason>"
    C p1..p6 e1..e6 w1..w6
                        check one waypoint       -> "ok <ns> c1..c6" | "err <ns> <reason>"
    Q                   quit                     -> "mem <VmHWM kB> <exceptions>"

<ns> is the time inside the guard's check(), from time.perf_counter_ns().
Any exception other than GuardStop also stops the sequence (fail closed)
and is counted, so a crash in a guard can't look like an approval.

Usage: python3 -I server.py --arm python|hun_from_python|mutant:<Name> [--lib PATH]
"""
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from guard import CubeGuard, GuardStop  # noqa: E402


def make_guard(arm, lib_path):
    if arm == "python":
        return CubeGuard()
    if arm == "hun_from_python":
        from hun_c_abi import HunCAbiGuard, load_library

        return HunCAbiGuard(load_library(lib_path))
    if arm.startswith("mutant:"):
        from mutants import MUTANTS

        return MUTANTS[arm.split(":", 1)[1]]()
    raise SystemExit(f"unknown arm {arm}")


def peak_rss_kb():
    # Linux only; 0 means "not measured" and the report prints n/a.
    try:
        with open("/proc/self/status") as fh:
            for line in fh:
                if line.startswith("VmHWM:"):
                    return int(line.split()[1])
    except OSError:
        pass
    return 0


def one_line(text):
    return " ".join(str(text).split())


def main():
    args = sys.argv[1:]
    arm = args[args.index("--arm") + 1]
    lib_path = args[args.index("--lib") + 1] if "--lib" in args else None
    guard = make_guard(arm, lib_path)
    exceptions = 0
    out = sys.stdout
    for line in sys.stdin:
        parts = line.split()
        if not parts:
            continue
        op = parts[0]
        if op == "Q":
            if hasattr(guard, "close"):
                guard.close()
            out.write(f"mem {peak_rss_kb()} {exceptions}\n")
            out.flush()
            return
        vals = [float(x) for x in parts[1:]]
        if op == "S":
            try:
                guard.start(vals)
                out.write("ok\n")
            except GuardStop as e:
                out.write(f"err {one_line(e)}\n")
            except Exception as e:  # fail closed, and count it
                exceptions += 1
                out.write(f"err exception {type(e).__name__}: {one_line(e)}\n")
        elif op == "C":
            p, enc, steps = vals[0:6], vals[6:12], vals[12:18]
            t0 = time.perf_counter_ns()
            try:
                cmd = guard.check(p, enc, steps)
                dt = time.perf_counter_ns() - t0
                out.write(f"ok {dt} " + " ".join(repr(c) for c in cmd) + "\n")
            except GuardStop as e:
                dt = time.perf_counter_ns() - t0
                out.write(f"err {dt} {one_line(e)}\n")
            except Exception as e:
                dt = time.perf_counter_ns() - t0
                exceptions += 1
                out.write(f"err {dt} exception {type(e).__name__}: {one_line(e)}\n")
        else:
            raise SystemExit(f"bad request {line!r}")
        out.flush()


if __name__ == "__main__":
    main()
