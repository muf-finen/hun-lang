"""Audit probes of hun-ros2-bridge (docs/audit/AUDIT_V0.9.0.md). Read-only: changes no file.

Usage: python3 -I docs/audit/probes/bridge_probe.py \
    integrations/ros2/hun_bridge/target/release/hun-ros2-bridge integrations/ros2/arm3.hun
"""
import json, subprocess, sys, time, statistics
bridge, prog = sys.argv[1], sys.argv[2]
def start():
    p = subprocess.Popen([bridge, prog], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
    ready = json.loads(p.stdout.readline())
    return p, ready
def ask(p, line):
    p.stdin.write(line + "\n"); p.stdin.flush()
    return json.loads(p.stdout.readline())
S = "q1=0,q2=0,q3=0"
# 1. Round-trip latency of one step over the line protocol.
p, ready = start()
ask(p, "open j1=0,j2=0,j3=0")
lat = []
for i in range(20000):
    v = 0.1 if i % 2 else 0.0
    t0 = time.perf_counter_ns()
    r = ask(p, f"step j1={v};{S}")
    lat.append(time.perf_counter_ns() - t0)
assert r["type"] == "step"
lat.sort()
q = lambda f: lat[min(len(lat) - 1, int(f * len(lat)))] / 1000
print(f"[1] bridge step round trip, 20000 steps: p50={q(.5):.1f}us p99={q(.99):.1f}us p99.9={q(.999):.1f}us max={lat[-1]/1000:.0f}us")
ask(p, "close"); p.wait()
# 2. The rate cap is per step, not per second: step as fast as possible.
p, _ = start()
ask(p, "open j1=0,j2=0,j3=0")
t0 = time.perf_counter()
pos = 0.0
for k in range(1, 11):
    r = ask(p, f"step j1={0.2*k:.1f};{S}")
    assert r["verdict"] == "accepted", r
    pos = [c["value"] for c in r["commands"] if c["joint"] == "j1"][0]
dt = time.perf_counter() - t0
print(f"[2] j1 moved 0 -> {pos:.2f} rad in 10 accepted steps over {dt*1000:.2f} ms wall time (= {pos/dt:.0f} rad/s); the cap is 0.2 rad per step")
ask(p, "close"); p.wait()
# 3. Missing sensor: verdict and commands.
p, _ = start()
ask(p, "open j1=0,j2=0,j3=0")
r = ask(p, "step j1=0.1;q1=0,q3=0")
print(f"[3] q2 missing, AI proposes j1=0.1: verdict={r['verdict']} j1_sent={[c['value'] for c in r['commands'] if c['joint']=='j1'][0]} missing={r.get('missing_sensors')} hold={r.get('hold_evidence')}")
# 4. Sensor far from the commanded position (tracking error) is not checked by arm3.hun.
r = ask(p, "step j1=0.2;q1=1.9,q2=0,q3=0")
print(f"[4] q1 reads 1.9 rad while j1 was commanded 0.0, AI proposes 0.2: verdict={r['verdict']} j1_sent={[c['value'] for c in r['commands'] if c['joint']=='j1'][0]}")
ask(p, "close"); p.wait()
