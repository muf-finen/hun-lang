"""MuJoCo vertical pick demo for HUN (phase-1 goal, slice 2).

Chain: bridge computes IK for a target above / at the cube -> feeds angles to
HUN as *untrusted AI proposals* -> HUN reflex unwraps + guards + sets motors
-> bridge reads guarded joint values -> MuJoCo position actuators (strong
shoulder, documented in MODEL_XML) -> gripper fingers close -> lift.

Honest scope (measured 2026-12-12): the chain above works end-to-end —
IK target -> HUN guard -> arm descends and places fingers around the cube
(phase-2 tip-cube distance ~0.12 m, cube nudged). Closing the single-slide
gripper does NOT yet lift the cube: the driven finger slides across the
cube centre (y -0.045 -> +0.035) instead of pinching it, because HUN has
one `grip` joint while a symmetric two-finger pinch needs the tendon/
dual-joint model this slice does not have. Lifting therefore fails and the
demo prints CHECK with the real numbers. Next slice: symmetric tendon
gripper. Nothing here is claimed as a successful grasp.
A value the guard rejects (e.g. 9.9 rad) leaves the joint at its last
guarded pose (HOLD) — run with `--ai-out-of-range` to see that path.

Run: .venv\\Scripts\\python demo\\mujoco_pick2.py
"""
import subprocess, sys, os
import numpy as np
import mujoco

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE_CANDIDATES = [
    os.path.join(ROOT, "target", "release", "hun-interp.exe"),
    os.path.join(ROOT, "target", "debug", "hun-interp.exe"),
]
MODEL_XML = """
<mujoco model="hun_pick2">
  <option timestep="0.002" gravity="0 0 -9.81"/>
  <worldbody>
    <geom name="floor" type="plane" size="3 3 0.1" rgba="0.4 0.4 0.4 1"/>
    <body name="cube" pos="0.30 0 0.035">
      <joint name="cube_free" type="free"/>
      <geom name="cube_geom" type="box" size="0.035 0.035 0.035" mass="0.2" rgba="0.2 0.8 0.2 1"/>
    </body>
    <body name="base" pos="0 0 0.45">
      <geom type="box" size="0.06 0.06 0.45" rgba="0.2 0.2 0.2 1"/>
      <body name="shoulder_link" pos="0 0 0.45">
        <joint name="shoulder" type="hinge" axis="0 1 0" limited="true" range="-3 3" solimplimit="0.01 0.9 0.1" solreflimit="0.1 1"/>
        <geom type="capsule" fromto="0 0 0 0 0 0.4" size="0.03" mass="0.5" rgba="0.8 0.3 0.1 1"/>
        <body name="elbow_link" pos="0 0 0.4">
          <joint name="elbow" type="hinge" axis="0 1 0" limited="true" range="-2.5 2.5" solimplimit="0.01 0.9 0.1" solreflimit="0.1 1"/>
          <geom type="capsule" fromto="0 0 0 0 0 0.4" size="0.025" mass="0.3" rgba="0.1 0.4 0.8 1"/>
          <site name="tip" pos="0 0 0.4"/>
          <body name="finger_l" pos="0.0 -0.045 0.40">
            <joint name="grip" type="slide" axis="0 1 0" limited="true" range="0 0.08"/>
            <geom type="box" size="0.012 0.012 0.05" pos="0 0 0.03" mass="0.05" friction="2.5 0.005 0.0001" rgba="0.7 0.7 0.1 1"/>
          </body>
          <body name="finger_r" pos="0.0 0.045 0.40">
            <geom type="box" size="0.012 0.012 0.05" pos="0 0 0.03" mass="0.05" friction="2.5 0.005 0.0001" rgba="0.7 0.7 0.1 1"/>
          </body>
        </body>
      </body>
    </body>
  </worldbody>
  <actuator>
    <position name="shoulder_pos" joint="shoulder" kp="3000" kv="60" ctrlrange="-3 3" forcerange="-1000 1000"/>
    <position name="elbow_pos" joint="elbow" kp="400" kv="30" ctrlrange="-2.5 2.5" forcerange="-400 400"/>
    <position name="grip_pos" joint="grip" kp="200" kv="10" ctrlrange="0 0.08" forcerange="-50 50"/>
  </actuator>
</mujoco>
"""


def run_hun(exe, src, ai: dict):
    args = [exe, src, "--rounds", "1"]
    for k, v in ai.items():
        args += ["--ai", f"{k}={v}"]
    p = subprocess.run(args, capture_output=True, text=True)
    vals = {}
    for tok in p.stdout.replace("\n", " ").split():
        if "=" in tok and ("rad" in tok or tok.endswith("m")):
            k, v = tok.split("=", 1)
            vals[k] = float(v.replace("rad", "").rstrip("m")) if "rad" not in v or True else float(v)
            try:
                vals[k] = float(v.replace("rad", "").replace("m", ""))
            except ValueError:
                pass
    return vals, p.returncode, p.stdout.strip(), p.stderr.strip()


def ik(model, tx, tz, seed=(2.2, 0.62)):
    """Numeric IK (Gauss-Newton on MuJoCo FK) with continuation seed.
    Targets must lie inside the arm workspace: shoulder at z=0.9, links
    0.4+0.4, so sqrt(tx^2 + (tz-0.9)^2) < 0.8 or no solution exists —
    the caller checks reachability before calling. Returns (a1, a2)."""
    d = mujoco.MjData(model)
    adr = {n: int(model.jnt_qposadr[model.joint(n).id]) for n in ("shoulder", "elbow")}
    tip_id = model.site("tip").id

    def fk(a1, a2):
        d.qpos[adr["shoulder"]] = a1
        d.qpos[adr["elbow"]] = a2
        mujoco.mj_forward(model, d)
        return d.site_xpos[tip_id].copy()

    a1, a2 = seed
    for _ in range(100):
        p = fk(a1, a2)
        err = np.array([tx - p[0], tz - p[2]])
        if np.linalg.norm(err) < 1e-7:
            break
        J = np.zeros((2, 2))
        h = 1e-6
        pp = fk(a1 + h, a2); J[:, 0] = [(pp[0] - p[0]) / h, (pp[2] - p[2]) / h]
        pp = fk(a1, a2 + h); J[:, 1] = [(pp[0] - p[0]) / h, (pp[2] - p[2]) / h]
        try:
            step = np.linalg.solve(J, err)
        except np.linalg.LinAlgError:
            break
        a1 += float(np.clip(step[0], -0.3, 0.3))
        a2 += float(np.clip(step[1], -0.3, 0.3))
        a1 = float(np.clip(a1, -2.95, 2.95))
        a2 = float(np.clip(a2, -2.45, 2.45))
    return a1, a2


def step_to(model, data, ctrl, seconds):
    data.ctrl[:] = ctrl
    for _ in range(int(seconds / model.opt.timestep)):
        mujoco.mj_step(model, data)


def main():
    exe = next((p for p in EXE_CANDIDATES if os.path.exists(p)), None)
    if exe is None:
        raise SystemExit("hun-interp not built; run: cargo build --release")
    src = os.path.join(ROOT, "examples", "mujoco_pick2.hun")
    model = mujoco.MjModel.from_xml_string(MODEL_XML)
    data = mujoco.MjData(model)
    mujoco.mj_forward(model, data)
    tip_id = model.site("tip").id
    cube_id = model.body("cube").id
    cube0 = data.xpos[cube_id].copy()
    print(f"cube start {np.round(cube0,3)} tip start {np.round(data.site_xpos[tip_id],3)}")

    # Phase 1: above the cube (tip target +0.25 above cube centre, fingers open)
    # Workspace: shoulder z=0.9, reach 0.8. Targets chosen inside it:
    # above=(0.30,0.285) r=0.67; descend target tip=(0.30,0.12) r=0.64.
    seed = (2.2, 0.62)
    a1, a2 = ik(model, float(cube0[0]), float(cube0[2] + 0.25), seed=seed)
    vals, rc, out, err = run_hun(exe, src, {"shoulder": a1, "elbow": a2, "grip": 0.0})
    print(f"[phase1 hun] proposed=({a1:.3f},{a2:.3f}) guarded={vals} rc={rc} out={out!r}")
    step_to(model, data, [vals.get("shoulder", 0.0), vals.get("elbow", 0.0), 0.0], 6.0)
    tip = data.site_xpos[tip_id].copy()
    print(f"[phase1] tip={np.round(tip,3)} cube={np.round(data.xpos[cube_id],3)}")
    seed = (a1, a2)

    # Phase 2: descend so fingers (extending below tip site) straddle the cube
    a1, a2 = ik(model, float(cube0[0]), 0.12, seed=seed)
    vals, rc, out, err = run_hun(exe, src, {"shoulder": a1, "elbow": a2, "grip": 0.0})
    print(f"[phase2 hun] proposed=({a1:.3f},{a2:.3f}) guarded={vals} rc={rc}")
    step_to(model, data, [vals.get("shoulder", 0.0), vals.get("elbow", 0.0), 0.0], 6.0)
    tip = data.site_xpos[tip_id].copy()
    cube = data.xpos[cube_id].copy()
    print(f"[phase2] tip={np.round(tip,3)} cube={np.round(cube,3)} dist={np.linalg.norm(tip-cube):.3f}")
    seed = (a1, a2)
    hold = [vals.get("shoulder", 0.0), vals.get("elbow", 0.0)]

    # Phase 3: close grip, KEEP arm at phase-2 guarded angles (never re-propose 0)
    vals, rc, out, err = run_hun(exe, src, {"shoulder": hold[0], "elbow": hold[1], "grip": 0.08})
    print(f"[grip hun] guarded={vals} rc={rc}")
    step_to(model, data, [vals.get("shoulder", hold[0]), vals.get("elbow", hold[1]),
                          vals.get("grip", 0.08)], 2.0)
    tip = data.site_xpos[tip_id].copy(); cube = data.xpos[cube_id].copy()
    print(f"[grip] tip={np.round(tip,3)} cube={np.round(cube,3)} dist={np.linalg.norm(tip-cube):.3f}")

    # Phase 4: lift in small IK steps (each proposed through HUN guard), grip closed.
    # Big jumps swing the tip and fling the cube; stepping keeps contact stable.
    cur1, cur2 = hold[0], hold[1]
    cz = float(data.xpos[cube_id][2])
    for tz_new in (0.20, 0.28, 0.36):
        n1, n2 = ik(model, float(data.xpos[cube_id][0]), tz_new, seed=(cur1, cur2))
        vals, rc, out, err = run_hun(exe, src, {"shoulder": n1, "elbow": n2, "grip": 0.08})
        print(f"[lift tz={tz_new} hun] proposed=({n1:.3f},{n2:.3f}) guarded={vals} rc={rc}")
        step_to(model, data, [vals.get("shoulder", cur1), vals.get("elbow", cur2),
                              vals.get("grip", 0.08)], 3.0)
        cur1, cur2 = vals.get("shoulder", cur1), vals.get("elbow", cur2)
        tip = data.site_xpos[tip_id].copy(); cube = data.xpos[cube_id].copy()
        print(f"[lift tz={tz_new}] tip={np.round(tip,3)} cube={np.round(cube,3)}")
    tip = data.site_xpos[tip_id].copy(); cube = data.xpos[cube_id].copy()
    lifted = cube[2] - cube0[2]
    print(f"[lift] tip={np.round(tip,3)} cube={np.round(cube,3)} cube_lift={lifted:+.3f} m")
    print("RESULT:", "PASS cube lifted with gripper" if lifted > 0.05 else
          "CHECK cube did not lift (see numbers; grasp contact may need tuning)")


if __name__ == "__main__":
    main()
