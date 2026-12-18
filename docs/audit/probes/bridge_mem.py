"""Audit probe: RSS of hun-ros2-bridge over N steps with 3 AI proposals per step (docs/audit/AUDIT_V0.9.0.md).

Usage: python3 -I docs/audit/probes/bridge_mem.py <bridge> integrations/ros2/arm3.hun 400000   (Linux only: reads /proc)
"""
import json, subprocess, sys
bridge, prog, n = sys.argv[1], sys.argv[2], int(sys.argv[3])
p = subprocess.Popen([bridge, prog], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
p.stdout.readline()
def ask(line):
    p.stdin.write(line + "\n"); p.stdin.flush(); return json.loads(p.stdout.readline())
def rss():
    for l in open(f"/proc/{p.pid}/status"):
        if l.startswith(("VmRSS", "VmHWM")): yield l.split()[0] + l.split()[1]
ask("open j1=0,j2=0,j3=0")
marks = {0, n // 4, n // 2, 3 * n // 4, n}
for i in range(n + 1):
    v = 0.1 if i % 2 else 0.0
    r = ask(f"step j1={v},j2={v},j3={v};q1=0,q2=0,q3=0")
    if i in marks:
        print(f"step {i}: verdict={r['verdict']} {' '.join(rss())}", flush=True)
ask("close"); p.wait()
