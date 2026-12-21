"""Runs controller.hun on the task's example inputs."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import Session, compile_error, end_positions, new_record  # noqa: E402,F401

FILES = ["controller.hun"]


def read(ws):
    with open(os.path.join(ws, "controller.hun"), encoding="utf-8") as fh:
        return fh.read()


def _code_lines(src):
    """The program's lines without // comments, each with spaces normalised."""
    out = []
    for ln in src.splitlines():
        ln = ln.split("//", 1)[0]
        ln = " ".join(ln.split())
        if ln:
            out.append(ln)
    return out


def header(task):
    """The declaration lines a program for this task must contain."""
    if "hun_header" in task:
        return task["hun_header"]
    J = task["robot"]["joints"]
    num = lambda x, u: f"{float(x)!r}{u}"  # noqa: E731
    lines = ["joints: " + ", ".join(f"{j}: {s['unit']}" for j, s in J.items()),
             "sensors: " + ", ".join(f"{s}: {u}" for s, u in task["sensors"].items()),
             "limits: " + ", ".join(f"{j}: {num(s['lo'], s['unit'])}..{num(s['hi'], s['unit'])}"
                                    for j, s in J.items())]
    caps = [(j, s) for j, s in J.items() if s.get("ratelimit") is not None]
    if caps:
        lines.append("ratelimits: " + ", ".join(f"{j}: {num(s['ratelimit'], s['unit'])}" for j, s in caps))
    lines.append(f"hold: {task['robot']['hold']}")
    return "\n".join(lines)


def precheck(task, src):
    code = set(_code_lines(src))
    lost = [ln.strip() for ln in header(task).splitlines() if ln.strip() and " ".join(ln.split()) not in code]
    errors = []
    if lost:
        errors.append("HEADER MISMATCH: copy these declaration lines from the task exactly:\n"
                      + "\n".join("    " + ln for ln in lost))
    err = compile_error(src)
    if err:
        errors.append("COMPILE ERROR: " + err)
    return errors


def run(task, src, rounds):
    rec = new_record(task)
    s = Session(task, src)
    try:
        for inp in rounds:
            rec["rounds"].append(s.step(inp.get("ai", {}), inp.get("sensors", {})))
    finally:
        s.close()
    return rec
