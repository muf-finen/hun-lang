"""C ABI session step latency as a Python host sees it (ctypes), one lib.
usage: python3 cabi_latency.py <libhun_interp.so> <policy.hun> <steps>"""
import ctypes, hashlib, json, random, sys, time
lib = ctypes.CDLL(sys.argv[1]); src = open(sys.argv[2]).read().encode(); n = int(sys.argv[3])
lib.hun_session_open.restype = ctypes.c_void_p
lib.hun_session_open.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p]
lib.hun_session_step.restype = ctypes.c_void_p
lib.hun_session_step.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p]
lib.hun_free_string.argtypes = [ctypes.c_void_p]
lib.hun_session_close.argtypes = [ctypes.c_void_p]
seeds = b"shoulder=0.0,elbow=0.0,gripper=0.04"
h = lib.hun_session_open(src, seeds, None)
assert h
rng = random.Random(1); pos = {"shoulder": 0.0, "elbow": 0.0}
times = []; outs = []
for i in range(n):
    sh = pos["shoulder"] + rng.uniform(-0.09, 0.09); el = pos["elbow"] + rng.uniform(-0.09, 0.09)
    ai = f"shoulder={sh!r},elbow={el!r},gripper={rng.uniform(0, 0.08)!r}".encode()
    se = f"shoulder_angle={sh!r},elbow_angle={el!r},grip_force=1.0".encode()
    t0 = time.perf_counter_ns(); p = lib.hun_session_step(h, ai, se); t1 = time.perf_counter_ns()
    out = ctypes.string_at(p).decode(); lib.hun_free_string(p)
    times.append(t1 - t0); outs.append(out)
    d = json.loads(out)
    for k in pos:
        if k in d["motors_exact"]:
            pos[k] = float(d["motors_exact"][k].rstrip("rad"))
lib.hun_session_close(h)
times.sort()
print(f"{sys.argv[1]}: {n} steps p50 {times[n//2]/1e3:.1f} us p99 {times[int(n*0.99)]/1e3:.1f} us; replies sha256 {hashlib.sha256("\n".join(outs).encode()).hexdigest()[:16]}")
