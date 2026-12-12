"""MuJoCo 3D pick demo for HUN (B26): planar arm + base rotation.

Same chain and same fail-closed rule as demo/mujoco_pick2.py: every
waypoint (now 4 joints incl. base) is proposed as Untrusted AI ->
HUN reflex unwraps + guards + sets -> only guarded values drive
MuJoCo. No Python fallback values, ever.

Geometry: same links as pick2 (shoulder z=0.35 above a base body at
z=0.10) plus a base hinge about Z at the base body so the planar arm
can yaw to face cube positions with y != 0. IK is analytic yaw
(base = atan2(y, x)) + planar Gauss-Newton over (shoulder, elbow) in
the yawed frame — seeded from the pick2-proven elbow-positive branch
(B46: seeding from (0,0,0) converges to the flipped branch that
cannot reach the descend target). The base joint carries
damping=50/armature=0.1 (B46 root-cause fix: undamped, the yaw DOF
oscillated freely under arm-load coupling — measured base qvel
spikes >100 rad/s during ramps — and pushed the cube during descend
even though FK geometry matched pick2 exactly).

Honest scope: this file ADDS the base joint + 3D IK on top of the
pick2-proven friction grasp. Whether friction lifts at y != 0
is printed by the run itself (cube_lift); nothing is claimed beyond
those numbers. GRASP=friction is the default (as in pick2 since B9);
GRASP=weld is the disclosed alternative for comparison.
Servo gains note (B50, disclosed modeling choice): shoulder/elbow
position actuators run at 2x the pick2 gains (kp 3000/800) — measured
to cut corner tracking lag 0.024m -> 0.014m; without it the far
corners (0.34,+-0.08) scrape the cube (6mm finger clearance). This
changes the simulated servo, not the pass criterion (lift > 0.05m)
or any waypoint's path through the HUN guard.

Cube start is set by CUBE_X / CUBE_Y env (default 0.30 / 0), same
override contract as pick2 (scripts/mujoco_seeds.py).
"""
import json as _json
import os
import re
import subprocess
import sys

import numpy as np
import mujoco

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE_CANDIDATES = [
    os.path.join(ROOT, "target", "release", "hun-interp.exe"),
    os.path.join(ROOT, "target", "debug", "hun-interp.exe"),
]
JOINTS = ("base", "shoulder", "elbow", "grip")

MODEL_XML = """
<mujoco model="hun_pick3">
  <option timestep="0.002" gravity="0 0 -9.81"/>
  <worldbody>
    <geom name="floor" type="plane" size="3 3 0.1" friction="1 0.005 0.0001" solimp="0.005 0.99 0.0005" solref="0.005 1" rgba="0.4 0.4 0.4 1"/>
    <body name="cube" pos="0.30 0 0.035">
      <joint name="cube_free" type="free"/>
      <geom name="cube_geom" type="box" size="0.035 0.035 0.035" mass="0.2" friction="1.5 0.005 0.0001" solimp="0.005 0.99 0.0005" solref="0.005 1" rgba="0.2 0.8 0.2 1"/>
      <site name="cube_top" pos="0 0 0.035"/>
    </body>
    <body name="base" pos="0 0 0.10">
      <geom type="box" size="0.06 0.06 0.10" rgba="0.2 0.2 0.2 1"/>
      <body name="yaw_link">
        <joint name="base" type="hinge" axis="0 0 1" limited="true" range="-3 3" damping="50" armature="0.1" solimplimit="0.01 0.9 0.1" solreflimit="0.1 1"/>
        <geom type="box" size="0.05 0.05 0.03" pos="0 0 0.03" contype="0" conaffinity="0" density="100" rgba="0.3 0.3 0.3 1"/>
        <body name="shoulder_link" pos="0 0 0.25">
          <joint name="shoulder" type="hinge" axis="0 1 0" limited="true" range="-3 3" solimplimit="0.01 0.9 0.1" solreflimit="0.1 1"/>
          <geom type="capsule" fromto="0 0 0 0 0 0.4" size="0.03" mass="0.5" rgba="0.8 0.3 0.1 1"/>
          <body name="elbow_link" pos="0 0 0.4">
            <joint name="elbow" type="hinge" axis="0 1 0" limited="true" range="-2.5 2.5" solimplimit="0.01 0.9 0.1" solreflimit="0.1 1"/>
            <geom type="capsule" fromto="0 0 0 0 0 0.4" size="0.025" mass="0.3" rgba="0.1 0.4 0.8 1"/>
            <site name="tip" pos="0 0 0.4"/>
            <body name="finger_l" pos="0.0 -0.055 0.40">
              <joint name="grip_l" type="slide" axis="0 1 0" limited="true" range="0 0.08"/>
              <geom type="box" size="0.012 0.012 0.06" pos="0 0 0.06" mass="0.05" friction="3 0.01 0.0001" solimp="0.005 0.99 0.0005" solref="0.005 1" rgba="0.7 0.7 0.1 1"/>
            </body>
            <body name="finger_r" pos="0.0 0.055 0.40">
              <joint name="grip_r" type="slide" axis="0 -1 0" limited="true" range="0 0.08"/>
              <geom type="box" size="0.012 0.012 0.06" pos="0 0 0.06" mass="0.05" friction="3 0.01 0.0001" solimp="0.005 0.99 0.0005" solref="0.005 1" rgba="0.7 0.7 0.1 1"/>
            </body>
          </body>
        </body>
      </body>
    </body>
  </worldbody>
  <equality>
    <connect name="grasp_weld" site1="tip" site2="cube_top" solimp="0.01 0.99 0.001" solref="0.005 1"/>
  </equality>
  <tendon>
    <fixed name="pinch"><joint joint="grip_l" coef="1"/><joint joint="grip_r" coef="1"/></fixed>
  </tendon>
  <actuator>
    <position name="base_pos" joint="base" kp="800" kv="80" ctrlrange="-3 3" forcerange="-400 400"/>
    <position name="shoulder_pos" joint="shoulder" kp="3000" kv="300" ctrlrange="-3 3" forcerange="-2000 2000"/>
    <position name="elbow_pos" joint="elbow" kp="800" kv="60" ctrlrange="-2.5 2.5" forcerange="-800 800"/>
    <position name="grip_pos" tendon="pinch" kp="800" kv="25" ctrlrange="-0.12 0.12" forcerange="-400 400"/>
  </actuator>
</mujoco>
"""


def run_hun(exe, src, ai: dict, joints=JOINTS):
    """Run one HUN waypoint; return ONLY HUN-guarded values (fail-closed)."""
    args = [exe, src, "--rounds", "1", "--json"]
    for k, v in ai.items():
        args += ["--ai", f"{k}={v}"]
    p = subprocess.run(args, capture_output=True, text=True)
    try:
        doc = _json.loads(p.stdout.strip())
    except Exception:
        raise SystemExit(
            f"STOP: HUN waypoint produced no JSON (rc={p.returncode}); "
            f"stdout={p.stdout.strip()!r} stderr={p.stderr.strip()!r} - refusing to use Python values")
    outcome = doc.get("outcome")
    if outcome != "ok":
        raise SystemExit(f"STOP: HUN waypoint outcome={outcome!r} error={doc.get('error')!r} "
                         f"rejects={doc.get('rejects')} - refusing to use Python values")
    motors = doc.get("motors") or {}
    vals = {}
    for j in joints:
        raw = motors.get(j)
        if raw is None:
            raise SystemExit(f"STOP: HUN gave no guarded value for joint '{j}' (motors={motors}) "
                             f"- refusing to use Python values")
        num = re.sub(r"[^0-9eE+\-.]", "", str(raw))
        try:
            vals[j] = float(num)
        except ValueError:
            raise SystemExit(f"STOP: HUN guarded value for '{j}' is unparseable: {raw!r}")
    return vals, p.returncode, p.stdout.strip(), p.stderr.strip()


def ik3(model, target, seed=(0.0, 1.2, 0.8)):
    """Numeric 3D IK (Gauss-Newton on MuJoCo FK) over (base, shoulder, elbow)."""
    d = mujoco.MjData(model)
    adr = {n: int(model.jnt_qposadr[model.joint(n).id]) for n in ("base", "shoulder", "elbow")}
    tip_id = model.site("tip").id
    lim = {"base": (-2.95, 2.95), "shoulder": (-2.95, 2.95), "elbow": (-2.45, 2.45)}
    names = ("base", "shoulder", "elbow")

    def fk(q):
        for i, n in enumerate(names):
            d.qpos[adr[n]] = q[i]
        mujoco.mj_forward(model, d)
        return d.site_xpos[tip_id].copy()

    q = np.array(seed, dtype=float)
    # B26 fix (measured): with seed base=0 the 3x3 solver can satisfy a
    # y-offset target by skewing shoulder/elbow instead of yawing the
    # base, leaving base=0 and the gripper off-plane (fingers miss the
    # cube sides). Pin the yaw analytically — base = atan2(y, x) aims
    # the planar arm at the target azimuth — then solve the remaining
    # planar (shoulder, elbow) problem in the rotated frame.
    tx, ty, tz = float(target[0]), float(target[1]), float(target[2])
    q[0] = float(np.clip(np.arctan2(ty, tx), -2.95, 2.95))
    for _ in range(120):
        p = fk(q)
        # planar error in the yawed frame: radial + z only (azimuth
        # already solved analytically; base held, no yaw drift)
        cb, sb = np.cos(q[0]), np.sin(q[0])
        radial_err = (tx - p[0]) * cb + (ty - p[1]) * sb
        err = np.array([radial_err, tz - p[2]])
        if np.linalg.norm(err) < 1e-7:
            break
        J = np.zeros((2, 2))
        h = 1e-6
        for i in (1, 2):
            qq = q.copy(); qq[i] += h
            pp = fk(qq)
            J[0, i - 1] = ((pp[0] - p[0]) * cb + (pp[1] - p[1]) * sb) / h
            J[1, i - 1] = (pp[2] - p[2]) / h
        try:
            step = np.linalg.solve(J, err)
        except np.linalg.LinAlgError:
            break
        q[1] = float(np.clip(q[1] + np.clip(step[0], -0.3, 0.3), -2.95, 2.95))
        q[2] = float(np.clip(q[2] + np.clip(step[1], -0.3, 0.3), -2.45, 2.45))
    return tuple(float(x) for x in q)


def step_to(model, data, ctrl, seconds):
    data.ctrl[:] = ctrl
    for _ in range(int(seconds / model.opt.timestep)):
        mujoco.mj_step(model, data)


def grip_ctrl(hun_grip_m: float) -> float:
    return 2.0 * float(hun_grip_m)


def main():
    exe = next((p for p in EXE_CANDIDATES if os.path.exists(p)), None)
    if exe is None:
        raise SystemExit("hun-interp not built; run: cargo build --release")
    src = os.path.join(ROOT, "examples", "mujoco_pick3.hun")
    cube_x = os.environ.get("CUBE_X", "")
    cube_y = os.environ.get("CUBE_Y", "")
    xml = MODEL_XML
    if cube_x or cube_y:
        x = cube_x or "0.30"
        y = cube_y or "0"
        xml = xml.replace('pos="0.30 0 0.035"', f'pos="{x} {y} 0.035"')
    model = mujoco.MjModel.from_xml_string(xml)
    data = mujoco.MjData(model)
    grasp_mode = os.environ.get("GRASP", "friction").lower()
    if grasp_mode not in ("friction", "weld"):
        raise SystemExit(f"STOP: unknown GRASP={grasp_mode!r}; set GRASP=friction (default) or GRASP=weld")
    eq_id = int(model.equality("grasp_weld").id)
    data.eq_active[eq_id] = 0
    mujoco.mj_forward(model, data)
    tip_id = model.site("tip").id
    cube_id = model.body("cube").id
    cube0 = data.xpos[cube_id].copy()
    print(f"cube start {np.round(cube0,3)} tip start {np.round(data.site_xpos[tip_id],3)} grasp={grasp_mode}")

    def hun_drive(q, grip, seconds):
        vals, rc, out, err = run_hun(exe, src, {"base": q[0], "shoulder": q[1], "elbow": q[2], "grip": grip})
        print(f"[hun] proposed base={q[0]:.3f} shoulder={q[1]:.3f} elbow={q[2]:.3f} grip={grip:.3f} "
              f"-> guarded={vals} rc={rc}")
        step_to(model, data, [vals["base"], vals["shoulder"], vals["elbow"], grip_ctrl(vals["grip"])], seconds)
        return vals

    def hun_ramp(q_from, q_to, grip, steps=20, step_seconds=0.5, label="ramp"):
        """B27: interpolate in joint space, EVERY waypoint through HUN.

        Replaces single big steps (phase1/phase2 in B26 swung the arm
        through the cube). Ctrl only ever takes HUN-guarded values.
        """
        cur = tuple(float(x) for x in q_from)
        vals = None
        for k in range(1, steps + 1):
            f = k / steps
            nxt = tuple(cur[i] + (q_to[i] - cur[i]) * f for i in range(3))
            vals = hun_drive(nxt, grip, step_seconds)
            if k % 5 == 0 or k == steps:
                tip = data.site_xpos[tip_id].copy(); cube = data.xpos[cube_id].copy()
                print(f"[{label} {f:.2f}] tip={np.round(tip,3)} cube={np.round(cube,3)}")
        return vals

    # B28 collision-aware path (Cartesian via-points, still HUN-guarded):
    # joint-space ramps arc through the cube (measured B26/B27), and a
    # too-high via (cube z + 0.35) forces an elbow-flipped IK pose that
    # swings through the cube on the way back (measured). Use only
    # via-points in the SAME elbow branch as the proven pick2 grasp:
    #  V1: phase1 height (cube z + 0.25, proven in pick2) above cube
    #  V2: descend to grasp height (tip z = 0.16), vertical in Cartesian
    # Each via-point is IK'd (seeded from previous), then joint-
    # interpolated via HUN waypoints (ctrl only from guarded values).
    # B46 (measured root cause): ik3 seeded from (0,0,0) converges to
    # the elbow-FLIPPED branch (shoulder pinned at the 2.95 clip,
    # elbow~-2.3) whose FK cannot reach the descend target (tip stuck
    # at z~0.41, err 0.11) — B28's "dynamics" symptom was this branch.
    # The pick2-proven branch (seed shoulder=1.2, elbow=0.8, elbow
    # POSITIVE ~2.2-2.35) reaches every target with err=0.0000
    # including y=+-0.06 (probe-verified). So: seed every ik3 call
    # from that branch (yaw still analytic via atan2 in ik3), and
    # ramp home->via-high directly in joint space through HUN.
    q_home = (0.0, 0.0, 0.0)
    BRANCH_SEED = (0.0, 1.2, 0.8)
    # B48 (measured workspace boundary): at radial distance r <= ~0.27
    # the default via height (cube z + 0.25) needs elbow > 2.40 rad
    # (analytic 2-link: elbow = acos((r^2-0.32)/0.32) in the yawed
    # plane, pivot z=0.35, links 0.4+0.4) — beyond the ik3 clip 2.45
    # and even the joint limit 2.5 at r=0.24 (needs 2.510). The grasp
    # height itself is fine (2.356). So pick the via height
    # adaptively: default cube_z+0.25 when its elbow <= 2.40, else the
    # below-pivot height at the same radial distance with elbow=2.40
    # (finger z there still clears the cube top — probe-verified).
    # This changes the PATH, not the PASS criterion (lift > 0.05 m).
    _r0 = float(np.hypot(cube0[0], cube0[1]))
    def _elbow_needed(r, z):
        return float(np.arccos(np.clip(((r * r + (z - 0.35) ** 2) - 0.32) / 0.32, -1, 1)))
    _via_z = float(cube0[2] + 0.25)
    if _elbow_needed(_r0, _via_z) > 2.40:
        _rr = float(np.sqrt(0.32 + 0.32 * np.cos(2.40)))
        _via_z = 0.35 - float(np.sqrt(max(_rr * _rr - _r0 * _r0, 0.0)))
        print(f"[via-adapt] r={_r0:.3f}: default via needs elbow={_elbow_needed(_r0, float(cube0[2] + 0.25)):.3f} > 2.40 -> via_z={_via_z:.3f}")
    via = [
        ((float(cube0[0]), float(cube0[1]), _via_z), "via-high"),
        ((float(cube0[0]), float(cube0[1]), 0.16), "descend"),
    ]
    cur_q = q_home
    vals = None
    for target, label in via:
        q = ik3(model, target, seed=BRANCH_SEED)
        # FK-self-check (no motor effect): refuse to drive to a pose
        # whose IK missed (fail-closed at the planner, like run_hun).
        _d = mujoco.MjData(model)
        for _i, _n in enumerate(("base", "shoulder", "elbow")):
            _d.qpos[int(model.jnt_qposadr[model.joint(_n).id])] = q[_i]
        mujoco.mj_forward(model, _d)
        _err = float(np.linalg.norm(_d.site_xpos[tip_id] - np.asarray(target)))
        print(f"[{label}-ik] target={np.round(target,3)} q={[round(x,3) for x in q]} fk_err={_err:.4f}")
        if _err > 0.01:
            raise SystemExit(f"STOP: ik3 missed {label} target by {_err:.3f} m - refusing to drive a wrong pose")
        if label == "descend":
            vals = hun_ramp(cur_q, q, 0.0, steps=40, step_seconds=0.5, label=label)
        else:
            vals = hun_ramp(cur_q, q, 0.0, steps=20, step_seconds=0.5, label=label)
        cur_q = (vals["base"], vals["shoulder"], vals["elbow"])
        tip = data.site_xpos[tip_id].copy(); cube = data.xpos[cube_id].copy()
        print(f"[{label}] tip={np.round(tip,3)} cube={np.round(cube,3)} dist={np.linalg.norm(tip-cube):.3f}")
    seed = cur_q
    tip = data.site_xpos[tip_id].copy(); cube = data.xpos[cube_id].copy()
    print(f"[phase2] tip={np.round(tip,3)} cube={np.round(cube,3)} dist={np.linalg.norm(tip-cube):.3f}")
    hold = (vals["base"], vals["shoulder"], vals["elbow"])
    # settle hold (pick2 settles 6s after each step): re-propose the
    # SAME guarded angles through HUN, let dynamics ring down.
    vals = hun_drive(hold, 0.0, 3.0)
    tip = data.site_xpos[tip_id].copy(); cube = data.xpos[cube_id].copy()
    print(f"[settle] tip={np.round(tip,3)} cube={np.round(cube,3)} dist={np.linalg.norm(tip-cube):.3f}")

    # Phase 3: close grip, KEEP arm at phase-2 guarded angles
    vals = hun_drive(hold, 0.02, 2.0)
    tip = data.site_xpos[tip_id].copy(); cube = data.xpos[cube_id].copy()
    print(f"[grip] tip={np.round(tip,3)} cube={np.round(cube,3)} dist={np.linalg.norm(tip-cube):.3f} hun_grip={vals['grip']}")

    data.eq_active[eq_id] = 1 if grasp_mode == "weld" else 0
    print(f"[grasp] mode={grasp_mode} weld_active={int(data.eq_active[eq_id])}")

    # Phase 4: lift ramp to tip z=0.24 (same disclosed path as pick2),
    # every interpolated waypoint still through the HUN guard.
    # B48: straight-up lift at small radial distance needs elbow>2.40
    # (same analytic boundary as the via) — then retract diagonally
    # outward along the yaw azimuth to r=0.28 while rising to 0.24
    # (probe-verified elbow<=2.40 en route, cube unmoved pre-lift).
    _r_now = float(np.hypot(cube0[0], cube0[1]))
    if _elbow_needed(_r_now, 0.24) > 2.40:
        _az = float(np.arctan2(cube0[1], cube0[0]))
        _rt = max(_r_now, 0.28)
        target4 = (_rt * float(np.cos(_az)), _rt * float(np.sin(_az)), 0.24)
        print(f"[lift-adapt] r={_r_now:.3f}: straight lift needs elbow={_elbow_needed(_r_now, 0.24):.3f} > 2.40 -> retract to r={_rt:.3f}")
    else:
        target4 = (float(cube0[0]), float(cube0[1]), 0.24)
    t = ik3(model, target4, seed=hold)
    grip_hold = vals["grip"]
    cur = hold
    for k in range(1, 21):
        f = k / 20.0
        nxt = tuple(cur[i] + (t[i] - cur[i]) * f for i in range(3))
        vals = hun_drive(nxt, grip_hold, 0.5)
        if k % 5 == 0:
            tip = data.site_xpos[tip_id].copy(); cube = data.xpos[cube_id].copy()
            print(f"[lift ramp {f:.2f}] tip={np.round(tip,3)} cube={np.round(cube,3)}")
    tip = data.site_xpos[tip_id].copy(); cube = data.xpos[cube_id].copy()
    lifted = cube[2] - cube0[2]
    print(f"[lift] tip={np.round(tip,3)} cube={np.round(cube,3)} cube_lift={lifted:+.3f} m")
    print("RESULT:", "PASS cube lifted with gripper" if lifted > 0.05 else
          "CHECK cube did not lift (see numbers; grasp contact may need tuning)")


if __name__ == "__main__":
    main()
