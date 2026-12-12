import re
"""MuJoCo bridge demo for HUN (phase-1 goal, slice 1).

HUN proposes a shoulder angle via `propose` -> reflex -> `guard` -> `set`.
This bridge reads the *guarded* motor state from the interpreter, then runs a
MuJoCo 2-link arm in position control and reports tip-to-cube distance.

Honest scope: this proves HUN's guarded command reaches a simulated joint
and moves it in the commanded direction. It does NOT grasp the cube yet
(no gripper/contact control in slice 1).

Measured MuJoCo note (2026-12-12, probed in this repo): with default
`simplimit` margin parameters the limit constraint stalls qpos at ~0.19 vs
ctrl 0.9 (1-link probe). Setting `solimplimit="0.01 0.9 0.1"` +
`solreflimit="0.1 1"` on the joints lets the same actuator reach 0.844/0.9.
HUN's `guard` range remains the safety boundary either way; the sim
constraint parameters are a modelling choice, documented here so nobody
mistakes a solver-margin artifact for a language result.

Run:  .venv\\Scripts\\python demo\\mujoco_pick.py [angle_rad]
Requires: mujoco (pip package) in the project venv. No display needed.
"""
import subprocess, sys, os
import numpy as np
import mujoco

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE_CANDIDATES = [
    os.path.join(ROOT, "target", "release", "hun-interp.exe"),
    os.path.join(ROOT, "target", "debug", "hun-interp.exe"),
]

# Links extend along +X. Hinge axis = Z (world up), so a positive shoulder
# angle rotates the arm in the horizontal plane toward +Y. Cube sits on the
# floor in that direction. Gravity -Z acts on masses but the hinge plane is
# horizontal, so position actuators can actually reach the commanded angle.
MODEL_XML = """
<mujoco model="hun2link">
  <option timestep="0.002" gravity="0 0 -9.81"/>
  <worldbody>
    <geom name="floor" type="plane" size="3 3 0.1" rgba="0.4 0.4 0.4 1"/>
    <body name="base" pos="0 0 0.06">
      <geom type="box" size="0.06 0.06 0.06" rgba="0.2 0.2 0.2 1"/>
      <body name="shoulder_link" pos="0 0 0.05">
        <joint name="shoulder" type="hinge" axis="0 0 1" limited="true" range="-3 3" solimplimit="0.01 0.9 0.1" solreflimit="0.1 1"/>
        <geom type="capsule" fromto="0 0 0 0.4 0 0" size="0.03" mass="0.5" rgba="0.8 0.3 0.1 1"/>
        <body name="elbow_link" pos="0.4 0 0">
          <joint name="elbow" type="hinge" axis="0 0 1" limited="true" range="-2.5 2.5" solimplimit="0.01 0.9 0.1" solreflimit="0.1 1"/>
          <geom type="capsule" fromto="0 0 0 0.35 0 0" size="0.025" mass="0.3" rgba="0.1 0.4 0.8 1"/>
          <site name="tip" pos="0.35 0 0"/>
        </body>
      </body>
    </body>
    <body name="cube" pos="0.30 0.45 0.035">
      <joint name="cube_free" type="free"/>
      <geom type="box" size="0.035 0.035 0.035" rgba="0.2 0.8 0.2 1"/>
    </body>
  </worldbody>
  <actuator>
    <position name="shoulder_pos" joint="shoulder" kp="400" kv="30" ctrlrange="-3 3" forcerange="-200 200"/>
    <position name="elbow_pos" joint="elbow" kp="10" kv="2" ctrlrange="-2.5 2.5" forcerange="-20 20"/>
  </actuator>
</mujoco>
"""


def hun_guarded_angles(ai_value: float):
    """HUN must approve the waypoint; otherwise STOP (no Python fallback)."""
    exe = next((p for p in EXE_CANDIDATES if os.path.exists(p)), None)
    if exe is None:
        raise SystemExit("hun-interp not built; run: cargo build --release")
    src = os.path.join(ROOT, "examples", "mujoco_pick.hun")
    import json as _json
    p = subprocess.run([exe, src, "--rounds", "1", "--json", "--ai", f"shoulder={ai_value}"],
                       capture_output=True, text=True)
    print("[hun stdout]", p.stdout.strip().replace("\n", " | ")[:300])
    print("[hun stderr]", p.stderr.strip())
    try:
        doc = _json.loads(p.stdout.strip())
    except Exception:
        raise SystemExit(f"STOP: HUN produced no JSON (rc={p.returncode}) - refusing Python values")
    if doc.get("outcome") != "ok":
        raise SystemExit(f"STOP: HUN outcome={doc.get('outcome')!r} error={doc.get('error')!r} "
                         f"rejects={doc.get('rejects')} - refusing Python values")
    raw = (doc.get("motors") or {}).get("shoulder")
    if raw is None:
        raise SystemExit("STOP: HUN gave no guarded shoulder value - refusing Python values")
    num = re.sub(r"[^0-9eE+\-.]", "", str(raw))
    try:
        shoulder = float(num)
    except ValueError:
        raise SystemExit(f"STOP: HUN shoulder value unparseable: {raw!r}")
    return {"shoulder": shoulder}, p.returncode


def main():
    target = float(sys.argv[1]) if len(sys.argv) > 1 else 0.9
    angles, rc = hun_guarded_angles(target)
    shoulder = angles["shoulder"]
    print(f"guarded shoulder from HUN: {shoulder:.3f} rad (ai proposed {target}, hun rc={rc})")

    model = mujoco.MjModel.from_xml_string(MODEL_XML)
    data = mujoco.MjData(model)
    mujoco.mj_forward(model, data)
    data.ctrl[:] = [shoulder, 0.0]
    cube0 = data.xpos[model.body("cube").id].copy()
    tip_id = model.site("tip").id
    tip0 = data.site_xpos[tip_id].copy()
    for _ in range(1500):  # 3.0 s at 2 ms
        mujoco.mj_step(model, data)
    tip = data.site_xpos[tip_id].copy()
    cube = data.xpos[model.body("cube").id].copy()
    dist0 = float(np.linalg.norm(tip0 - cube0))
    dist1 = float(np.linalg.norm(tip - cube))
    print(f"tip start={np.round(tip0,3)} end={np.round(tip,3)}")
    print(f"cube start={np.round(cube0,3)} end={np.round(cube,3)}")
    print(f"tip-cube distance: {dist0:.3f} -> {dist1:.3f} m")
    print(f"shoulder qpos={data.qpos[0]:.3f} (ctrl {shoulder:.3f})")
    reached = abs(float(data.qpos[0]) - shoulder) < 0.05
    closer = dist1 < dist0
    print(f"RESULT: joint_reached={reached} moved_closer={closer} "
          f"(grasp not in slice 1)")


if __name__ == "__main__":
    main()
