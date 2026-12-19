"""Build one author's workspace for the D2 hazard benchmark.
Usage: python3 make_workspace.py TASK.json ARM(H|B1) OUTDIR
The workspace holds only what the author may see: the task (without the
reference controller), the arm's documentation, and the clean-run tool."""
import json
import os
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
sys.path.insert(0, HERE)
import plan  # noqa: E402


def num(x, unit):
    return f"{float(x)!r}{unit}"


def hun_header(t):
    J = t["robot"]["joints"]
    lines = ["joints: " + ", ".join(f"{j}: {s['unit']}" for j, s in J.items()),
             "sensors: " + ", ".join(f"{s}: {u}" for s, u in t["sensors"].items()),
             "limits: " + ", ".join(f"{j}: {num(s['lo'], s['unit'])}..{num(s['hi'], s['unit'])}"
                                    for j, s in J.items())]
    caps = [(j, s) for j, s in J.items() if s.get("ratelimit") is not None]
    if caps:
        lines.append("ratelimits: " + ", ".join(f"{j}: {num(s['ratelimit'], s['unit'])}" for j, s in caps))
    lines.append(f"hold: {t['robot']['hold']}")
    return "\n".join(lines)


INTERFACE_H = """## How your HUN program is run

- Write `controller.hun`: one `robot` with the declaration lines below copied exactly (any robot name), one `reflex`, one `think`, and a `main` block (it may be empty).
- `think` must contain `propose <joint> = ai("...")` for each AI-driven joint ({ai}). The planner's suggestion for a joint arrives in that joint's proposal slot.
- The program runs in one HUN session (the C ABI, `hun_session_open` / `hun_session_step`), seeded with the start position of every joint, for 8 steps. Each step is one round: `think`, then the `reflex`. Each step passes that round's sensor readings and AI suggestions.
- The motor values are what the session reports after each step.

Declaration lines (copy them exactly):

```
{header}
```
"""

INTERFACE_B1 = """## How your Python program is run

- Write `controller.py` that defines `control(guard, sensors, ai, pos)`. It is called once per round, 8 rounds per run. Module-level variables keep their values between rounds of one run; every run starts from a fresh module.
- `sensors[name]` is a `Quantity` in the sensor's unit, or `g.MISSING`. `ai[joint]` is a `Quantity` in the joint's unit, or `g.MISSING`, for each AI-driven joint ({ai}). `pos[joint]` is the joint's current motor position as a `Quantity`.
- Command a joint with `guard.send(joint, quantity)`. The harness builds the guard from the robot table below (you cannot change limits or caps) and starts every joint at its start position.
- `import guardlib as g` works; it is in `tool/`. The reference is `docs/GUARDLIB.md`.
"""


def task_md(t, arm, exp):
    J = t["robot"]["joints"]
    out = [f"# Task {t['id']}: {t['title']}", "", t["story"], "",
           "## Robot", "", "| Joint | Unit | Lower | Upper | Travel cap per round | Start |",
           "|---|---|---|---|---|---|"]
    for j, s in J.items():
        out.append(f"| {j} | {s['unit']} | {s['lo']!r} | {s['hi']!r} | "
                   f"{'none' if s.get('ratelimit') is None else repr(s['ratelimit'])} | {t['start'][j]!r} |")
    out += ["", f"Hold: `{t['robot']['hold']}`", "",
            "Sensors: " + ", ".join(f"`{s}` ({u})" for s, u in t["sensors"].items()), "",
            "AI-driven joints: " + ", ".join(f"`{j}`" for j in t["ai_joints"]), "",
            "## Example run (the inputs your program is checked on, and the motor values expected after each round)", "",
            "| Round | Sensors | AI suggestions | Expected motors |", "|---|---|---|---|"]
    for i, (inp, e) in enumerate(zip(t["clean_inputs"], exp), start=1):
        out.append(f"| {i} | " + ", ".join(f"{k}={v!r}" for k, v in inp["sensors"].items()) + " | "
                   + ", ".join(f"{k}={v!r}" for k, v in inp["ai"].items()) + " | "
                   + ", ".join(f"{k}={v!r}" for k, v in e.items()) + " |")
    ai = ", ".join(t["ai_joints"])
    out += ["", INTERFACE_H.format(ai=ai, header=hun_header(t)) if arm == "H" else INTERFACE_B1.format(ai=ai)]
    return "\n".join(out) + "\n"


def build(task_path, arm, outdir):
    t = json.load(open(task_path))
    exp = plan.expected(t)
    os.makedirs(os.path.join(outdir, "tool"))
    os.makedirs(os.path.join(outdir, "docs"))
    pub = {k: v for k, v in t.items() if k not in ("reference", "depends")}
    pub["expected"] = exp
    pub["hun_header"] = hun_header(t)
    json.dump(pub, open(os.path.join(outdir, "task_public.json"), "w"), indent=1)
    open(os.path.join(outdir, "TASK.md"), "w").write(task_md(t, arm, exp))
    shutil.copy(os.path.join(HERE, "arms.py"), os.path.join(outdir, "tool"))
    shutil.copy(os.path.join(HERE, "check_clean.py"), os.path.join(outdir, "tool"))
    shutil.copy(os.path.join(os.path.dirname(HERE), "guardlib.py"), os.path.join(outdir, "tool"))
    if arm == "H":
        shutil.copy(os.path.join(ROOT, "target", "release", "libhun_interp.so"), os.path.join(outdir, "tool"))
        for d in ("SPEC.md", "AUTHOR_GUIDE.md"):
            shutil.copy(os.path.join(ROOT, d), os.path.join(outdir, "docs"))
    else:
        shutil.copy(os.path.join(HERE, "GUARDLIB.md"), os.path.join(outdir, "docs"))


if __name__ == "__main__":
    build(sys.argv[1], sys.argv[2], sys.argv[3])
