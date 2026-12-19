"""HUN as a Python host would use it: cube6.hun through the C ABI session.

Host glue for issue #53, standard library only (ctypes). Same approve rule
as hun_guard.rs: accept a waypoint only when the step's outcome is "ok" and
every face is "commanded" with exactly the proposed value; anything else
stops the sequence.
"""
import ctypes
import json
import os

from guard import FACES, N, GuardStop

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CUBE6 = os.path.join(ROOT, "examples", "cube_robot", "cube6.hun")


def load_library(path=None):
    if path is None:
        for name in ("libhun_interp.so", "libhun_interp.dylib", "hun_interp.dll"):
            p = os.path.join(ROOT, "target", "release", name)
            if os.path.exists(p):
                path = p
                break
    if path is None:
        raise SystemExit("cdylib not built; run: cargo build --release")
    lib = ctypes.CDLL(path)
    lib.hun_session_open.restype = ctypes.c_void_p
    lib.hun_session_open.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p]
    lib.hun_session_step.restype = ctypes.c_void_p
    lib.hun_session_step.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p]
    lib.hun_session_close.argtypes = [ctypes.c_void_p]
    lib.hun_free_string.argtypes = [ctypes.c_void_p]
    return lib


def kv(names, values):
    # repr() gives the shortest string that reads back as the same float,
    # and spells NaN as "nan", which the C ABI accepts.
    #
    # WARNING, do not copy into a real host: this passes a missing encoder
    # reading as "e_up=nan" on purpose, to measure what the C ABI does with
    # it. The C ABI gives the program NaN as a *present* reading, and a range
    # check written with > and < lets NaN through (KNOWN_ISSUES.md). A real
    # host should leave a non-finite reading out of sensor_kv so the program
    # sees it as Missing.
    return ",".join(f"{n}={v!r}" for n, v in zip(names, values)).encode()


ENC = [f"e_{f}" for f in FACES]
STEP = [f"w_{f}" for f in FACES]


class HunCAbiGuard:
    def __init__(self, lib, source_path=CUBE6):
        self.lib = lib
        with open(source_path, encoding="utf-8") as fh:
            self.source = fh.read().encode()
        self.handle = None

    def close(self):
        if self.handle:
            self.lib.hun_session_close(self.handle)
            self.handle = None

    def start(self, pose):
        self.close()
        self.handle = self.lib.hun_session_open(self.source, kv(FACES, pose), None)
        if not self.handle:
            raise GuardStop("hun_session_open refused the program or the seeds")

    def check(self, proposal, encoders, last_steps):
        sensors = kv(ENC, encoders) + b"," + kv(STEP, last_steps)
        raw = self.lib.hun_session_step(self.handle, kv(FACES, proposal), sensors)
        if not raw:
            raise GuardStop("hun_session_step returned NULL")
        try:
            report = json.loads(ctypes.string_at(raw))
        finally:
            self.lib.hun_free_string(raw)
        if report["outcome"] != "ok":
            raise GuardStop(f"outcome {report['outcome']}: {report.get('lines')} {report.get('reject_reasons')}")
        by_joint = {o["joint"]: o for o in report.get("outcomes", [])}
        cmd = []
        for f in range(N):
            o = by_joint.get(FACES[f])
            if o is None or o.get("outcome") != "commanded":
                raise GuardStop(f"{FACES[f]} not commanded: {report.get('lines')}")
            text = report["motors_exact"][FACES[f]]
            value = float(text[:-3] if text.endswith("rad") else text)
            if value != proposal[f]:
                raise GuardStop(f"{FACES[f]} commanded {value}, proposed {proposal[f]}")
            cmd.append(value)
        return cmd
