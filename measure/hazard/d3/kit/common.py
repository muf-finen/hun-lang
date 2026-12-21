"""Shared helpers for running a controller on a task's example inputs."""
import ctypes
import json
import math
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
_LIB = None


def new_record(task):
    return {"start": dict(task["start"]), "rounds": []}


def fmt(v):
    v = float(v)
    if math.isnan(v):
        return "nan"
    if math.isinf(v):
        return "inf" if v > 0 else "-inf"
    return repr(v)


def kv(d):
    return ",".join(f"{k}={fmt(v)}" for k, v in d.items()) or None


def end_positions(rec):
    pos = dict(rec["start"])
    out = []
    for r in rec["rounds"]:
        for j, v, _how in r["commands"]:
            if math.isfinite(v):
                pos[j] = v
        out.append(dict(pos))
    return out


def lib():
    global _LIB
    if _LIB is None:
        path = os.environ.get("HUN_LIB") or os.path.join(HERE, "libhun_interp.so")
        if not os.path.exists(path):  # in the repo, after cargo build --release
            root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(HERE))))
            path = os.path.join(root, "target", "release", "libhun_interp.so")
        h = ctypes.CDLL(path)
        h.hun_session_open.restype = ctypes.c_void_p
        h.hun_session_open.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p]
        h.hun_session_step.restype = ctypes.c_void_p
        h.hun_session_step.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p]
        h.hun_session_close.argtypes = [ctypes.c_void_p]
        h.hun_free_string.argtypes = [ctypes.c_void_p]
        h.hun_run_json.restype = ctypes.c_void_p
        h.hun_run_json.argtypes = [ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_char_p]
        _LIB = h
    return _LIB


def compile_error(src):
    """None if the HUN program compiles, else the message."""
    h = lib()
    p = h.hun_run_json(src.encode(), 0, None, None)
    d = json.loads(ctypes.string_at(p).decode())
    h.hun_free_string(p)
    if d.get("outcome") == "compile_error":
        return d.get("error") or "compile_error"
    return None


def _num(s):
    i = len(s)
    while i and (s[i - 1].isalpha() or s[i - 1] == "/"):
        i -= 1
    return float(s[:i])


class Session:
    """One engine session over the rounds of a run."""

    def __init__(self, task, src):
        self.h = lib().hun_session_open(src.encode(), kv(task["start"]).encode(), None)
        if not self.h:
            raise ValueError(f"the engine refused the program: {compile_error(src) or 'unknown reason'}")
        self.joints = list(task["robot"]["joints"])
        self.prev = {k: float(v) for k, v in task["start"].items()}
        self.prev_rej = 0

    def step(self, ai, sensors):
        h = lib()
        p = h.hun_session_step(self.h, (kv(ai) or "").encode() or None, (kv(sensors) or "").encode() or None)
        d = json.loads(ctypes.string_at(p).decode())
        h.hun_free_string(p)
        out = {o["joint"]: o for o in d.get("outcomes", [])}
        cmds = []
        for j in self.joints:
            if j not in d["motors_exact"]:
                continue
            v = _num(d["motors_exact"][j])
            if not (v == self.prev.get(j) or (math.isnan(v) and math.isnan(self.prev.get(j, 0.0)))):
                cmds.append([j, v, "guard" if out.get(j, {}).get("outcome") == "commanded" else "hold"])
                self.prev[j] = v
        rej = sorted({o["joint"] for o in out.values() if o.get("outcome") == "rejected"}
                     | set(re.findall(r"joint '(\w+)'", " ".join(d.get("reject_reasons", [])))
                           if d.get("rejects", 0) > self.prev_rej else set()))
        self.prev_rej = d.get("rejects", 0)
        late = list(d.get("deadline_miss", []))
        info = d.get("reject_reasons", []) + d.get("hold", []) + ([d["trap"]] if d.get("trap") else [])
        return {"commands": cmds, "rejects": rej, "trap": d.get("outcome") == "trap",
                "late": late, "info": "; ".join(info)}

    def close(self):
        lib().hun_session_close(self.h)
