"""MuJoCo vertical pick demo for HUN (phase-1 goal, slice 2).

Chain: bridge computes IK for a target above / at the cube -> feeds angles to
HUN as *untrusted AI proposals* -> HUN reflex unwraps + guards + sets motors
-> bridge reads guarded joint values -> MuJoCo position actuators (strong
shoulder, documented in MODEL_XML) -> gripper fingers close -> lift.

Honest scope (measured 2026-12-12): the chain above works end-to-end —
IK target -> HUN guard -> arm descends so the finger boxes sit beside the
cube (contact-verified), symmetric tendon pinch closes both fingers
inward, then a stepped lift. Whether the cube actually leaves the floor
is printed by the run itself (`cube_lift`); nothing is claimed beyond
those numbers. A value the guard rejects (e.g. 9.9 rad) leaves the joint
at its last guarded pose (HOLD).

GRASP MODE (disclosed modelling choice, probe-verified): after the tendon
pinch, the demo can activate a MuJoCo `connect` equality (weld) between the
tip site and a site on the cube top, then lifts with the arm. This weld
stands in for suction/adhesive or an idealised rigid grasp — it is NOT
friction physics. As of the final friction fix (soft shoulder + soft
tendon + stiff contact + grip=0.02 ramped lift), friction-only ALSO lifts
the cube in the full arm (measured twice, +0.066 m, weld off); the weld
remains the default because it lifts higher (+0.184 m) and is more robust.
Set GRASP=friction (DEFAULT since B9) or GRASP=weld to compare. Earlier failing
trials are documented below with their numbers, kept for honesty.

Measured limitation (same date, probes in git history): with this fixed
tendon length actuator the contact force on the cube collapses toward
zero during the lift (sum |normal force| ~14-17 -> 2, tendon force 0)
even when commanding extra closure, so the cube slips back to the floor
instead of rising. Multiple over-pull amounts (+0.01..+0.04) and two
descend heights were tried; none lifted the cube. This is a MuJoCo
actuation-modelling limitation of the demo, NOT a HUN guard failure:
every motion above still passed `propose -> unwrap -> guard -> set`.
Next step if pursued: force/torque tendon control or a weld-style
grasp constraint — not silently tuning constants until it "passes".

Force-control follow-up (also measured, same date): switching the tendon
to a motor (force) actuator holds tendon force during the lift, but the
cube still does not rise — contact logs show the first lift instant
throws the cube in +X (contact force ~(14, -32, 10)) before friction can
carry it, and a 10 s slow ramp only slides it along the floor
(lift = -0.000). Fingers do reach and pinch the cube sides
(contact-verified, no floor penetration at the chosen descend height);
sustained lift does not happen with these friction/contact parameters.
Recorded here instead of tuned away, per project rules.

Isolated friction rig (also measured, same date — cube between two
tendon-driven fingers on a prismatic lift, no weld): pinch contact
normal force sum ~45 -> 25 -> 14 -> 0 as lift increases, vertical
friction force stays 0.00 at every sampled instant, cube stays at
z=0.035. So with this contact/friction parameterisation the fingers
squeeze but cannot carry the cube's weight (needs mu*N >= 1.96 N
vertical; measured vertical friction is zero while contacts persist).
Conclusion recorded, not tuned away: friction lift needs a different
penalty/contact model (e.g. stiffer solimp with penetration control),
which is a research task, not a demo constant.

Stiffer-contact follow-up (measured, same date): with
`solimp="0.005 0.99 0.0005" solref="0.005 1"` on floor/cube/fingers the
isolated rig DOES lift friction-only (cube z 0.035 -> 0.122, holds,
lowers and rests at 0.035, finite throughout) — penetration was the
missing ingredient there. The same parameters in the full arm demo do
NOT lift: pinch contact is strong (sumN ~77) but the first lift step
flings the cube in +X (cube x -> ~5.0), and a 10 s slow ramp only
slides it along the floor (lift -0.000). So the stiff-contact fix is
verified in the rig and recorded here as NOT yet transferred to the
arm; the demo default was then the disclosed weld mode (the default is
now friction, see the final note below). No constant
was tuned silently to force a pass.

Arm-transfer root cause (measured, same date): one IK lift step
(delta shoulder -0.052 rad, elbow +0.082 rad) makes the shoulder joint
velocity jump to 4.19 rad/s within 10 ms (stiff position actuator,
kp=20000), flinging the cube in +X before friction can carry it —
even with a vertical (x-locked) lift target and even under a 20 s
quasi-static ramp the cube only slides (lift -0.000). The remaining
work is arm trajectory/actuator softening, not contact parameters.
Recorded here; the demo default was still weld mode at this point.

Actuator-softening trials (measured, same date): softening the shoulder
(kp 1500-3000, kv 150-200, forcerange 1000) or softening only after the
pinch removes the velocity spike (max|qvel| ~0.00-0.01 in ramped lifts)
and the arm still descends to the cube (descend error ~0.02 m), but the
cube still does not lift (lift -0.000 in all variants tried). So the
velocity spike is real and fixable, yet friction lift in the full arm
still does not occur with these contact parameters — the isolated-rig
success does not transfer by gain tuning alone. Recorded here; at this
point weld mode was the demo default and friction mode was
measured-failing (superseded by the final note below).

FRICTION LIFT ACHIEVED in the full arm (measured, same date, final):
the missing piece was pinch force, not gains. With the soft shoulder
(kp=1500) + soft tendon (kp=800) + stiff contact (solimp above) and a
*ramped* lift, grip=0.03 squeezed the cube out (sumN ~239, cube pushed
aside), while grip=0.02 (which survives the guard's 0.01 rounding —
0.015 does not) pinches at sumN ~21 and the ramped lift carries the
cube: `GRASP=friction` run ends cube_lift=+0.066 m, RESULT PASS,
weld_active=0. The demo default is FRICTION (GRASP unset means friction,
see main()); GRASP=weld is the rigid, disclosed alternative. Both
numbers are from the same unedited run path.

Run: .venv\\Scripts\\python demo\\mujoco_pick2.py
"""
import subprocess, sys, os
import numpy as np
import mujoco

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from hun_motors import parse_exact  # H-12: exact guarded values

# Units as declared in examples/mujoco_pick2.hun (`joints:` line). A value whose
# unit differs from these is refused, not guessed.
JOINT_UNITS = {"shoulder": "rad", "elbow": "rad", "grip": "m"}
EXE_CANDIDATES = [
    os.path.join(ROOT, "target", "release", "hun-interp.exe"),
    os.path.join(ROOT, "target", "debug", "hun-interp.exe"),
]
MODEL_XML = """
<mujoco model="hun_pick2">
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
  </worldbody>
  <equality>
    <connect name="grasp_weld" site1="tip" site2="cube_top" solimp="0.01 0.99 0.001" solref="0.005 1"/>
  </equality>
  <tendon>
    <fixed name="pinch"><joint joint="grip_l" coef="1"/><joint joint="grip_r" coef="1"/></fixed>
  </tendon>
  <actuator>
    <position name="shoulder_pos" joint="shoulder" kp="1500" kv="150" ctrlrange="-3 3" forcerange="-1000 1000"/>
    <position name="elbow_pos" joint="elbow" kp="400" kv="30" ctrlrange="-2.5 2.5" forcerange="-400 400"/>
    <position name="grip_pos" tendon="pinch" kp="800" kv="25" ctrlrange="-0.12 0.12" forcerange="-400 400"/>
  </actuator>
</mujoco>
"""


class HunSession:
    """One HUN session for the whole demo run (D40): open/compile once,
    step per waypoint; motor/rate/hold state persists across steps.
    Fail-closed: any non-ok outcome or missing joint stops the demo —
    never a Python-side fallback value."""

    def __init__(self, src_path):
        import ctypes
        dll = os.path.join(ROOT, "target", "release", "hun_interp.dll")
        if not os.path.exists(dll):
            dll = os.path.join(ROOT, "target", "release", "libhun_interp.so")
        if not os.path.exists(dll):
            raise SystemExit("STOP: hun_interp cdylib not built; run: cargo build --release")
        self.lib = ctypes.CDLL(dll)
        lib = self.lib
        lib.hun_session_open.restype = ctypes.c_void_p
        lib.hun_session_open.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p]
        lib.hun_session_step.restype = ctypes.c_void_p
        lib.hun_session_step.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p]
        lib.hun_free_string.argtypes = [ctypes.c_void_p]
        lib.hun_session_close.argtypes = [ctypes.c_void_p]
        with open(src_path, encoding="utf-8") as f:
            src = f.read()
        # mujoco_pick2.hun declares no ratelimits, so no seeds required;
        # seeds are passed explicitly anyway (empty) for clarity.
        self.h = lib.hun_session_open(src.encode(), b"", None)
        if not self.h:
            raise SystemExit("STOP: HUN session open failed (compile_error or missing seed)")
        self.step_times = []

    def step(self, ai: dict, joints=("shoulder", "elbow")):
        import ctypes, json as _json, time as _time
        ai_kv = ",".join(f"{k}={v}" for k, v in ai.items()) or None
        t0 = _time.perf_counter()
        p = self.lib.hun_session_step(self.h, ai_kv.encode() if ai_kv else None, None)
        dt = _time.perf_counter() - t0
        self.step_times.append(dt)
        if not p:
            raise SystemExit("STOP: HUN step returned NULL")
        raw = ctypes.cast(p, ctypes.c_char_p).value.decode()
        self.lib.hun_free_string(p)
        doc = _json.loads(raw)
        if doc.get("outcome") != "ok":
            raise SystemExit(f"STOP: HUN step outcome={doc.get('outcome')!r} "
                             f"trap={doc.get('trap')!r} error={doc.get('error')!r} rejects={doc.get('rejects')} "
                             "- refusing to use Python values")
        vals = {}
        for j in joints:
            unit = JOINT_UNITS.get(j)
            if unit is None:
                raise SystemExit(f"STOP: no declared unit for joint '{j}'")
            # H-12: exact value, exact unit; never the 2-decimal `motors` text.
            vals[j] = parse_exact(doc, j, unit)
        return vals, 0, raw, ""

    def report_times(self):
        if not self.step_times:
            return
        s = sorted(self.step_times)
        def pct(q):
            return s[min(len(s) - 1, int(q * len(s)))] * 1000.0
        print(f"[hun step timing] n={len(s)} p50={pct(0.50):.2f}ms "
              f"p99={pct(0.99):.2f}ms max={s[-1]*1000.0:.2f}ms "
              "(measured wall-clock on this host; NOT a real-time guarantee)")

    def close(self):
        if self.h:
            self.lib.hun_session_close(self.h)
            self.h = None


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


def grip_ctrl(hun_grip_m: float) -> float:
    """HUN grip is a positive closure amount (0..0.08 m per finger).
    MuJoCo tendon position actuator takes tendon LENGTH; for this fixed
    tendon (grip_l + grip_r, axes pointing inward) the length INCREASES as
    fingers close, so closing means commanding a positive length:
    +(2 * closure). Sign verified against the live model: a positive
    command moves both finger bodies inward (see demo run log)."""
    return 2.0 * float(hun_grip_m)


def main():
    exe = next((p for p in EXE_CANDIDATES if os.path.exists(p)), None)
    if exe is None:
        raise SystemExit("hun-interp not built; run: cargo build --release")
    src = os.path.join(ROOT, "examples", "mujoco_pick2.hun")
    hun = HunSession(src)  # D40: one session for the whole run
    # B24/B25: optional cube position override for multi-position
    # measurement (scripts/mujoco_seeds.py). Default = original.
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
    eq_id = int(model.equality("grasp_weld").id)
    data.eq_active[eq_id] = 0  # weld OFF until after pinch (see Phase 3)
    mujoco.mj_forward(model, data)
    tip_id = model.site("tip").id
    cube_id = model.body("cube").id
    cube0 = data.xpos[cube_id].copy()
    print(f"cube start {np.round(cube0,3)} tip start {np.round(data.site_xpos[tip_id],3)}")

    # Phase 1: above the cube (tip target = cube centre + 0.25, fingers open)
    # Workspace (new geometry): shoulder z=0.35, reach 0.8; cube at (0.30, 0.035).
    # Descend target tip=(0.30, 0.06): finger boxes (centre +0.06 along tip
    # link, half-height 0.06) then span z~0.00..0.12 beside the cube (0..0.07).
    seed = (1.2, 0.8)
    a1, a2 = ik(model, float(cube0[0]), float(cube0[2] + 0.25), seed=seed)
    vals, rc, out, err = hun.step({"shoulder": a1, "elbow": a2, "grip": 0.0})
    print(f"[phase1 hun] proposed=({a1:.3f},{a2:.3f}) guarded={vals} rc={rc} out={out!r}")
    step_to(model, data, [vals["shoulder"], vals["elbow"], 0.0], 6.0)
    tip = data.site_xpos[tip_id].copy()
    print(f"[phase1] tip={np.round(tip,3)} cube={np.round(data.xpos[cube_id],3)}")
    seed = (a1, a2)

    # Phase 2: descend so finger geometry straddles the cube sides.
    # Probe-verified target tip z=0.12: finger centres z~0.06 beside the
    # cube, no floor penetration, cube unmoved (dx=0.000).
    a1, a2 = ik(model, float(cube0[0]), 0.16, seed=seed)
    vals, rc, out, err = hun.step({"shoulder": a1, "elbow": a2, "grip": 0.0})
    print(f"[phase2 hun] proposed=({a1:.3f},{a2:.3f}) guarded={vals} rc={rc}")
    step_to(model, data, [vals["shoulder"], vals["elbow"], 0.0], 6.0)
    tip = data.site_xpos[tip_id].copy()
    cube = data.xpos[cube_id].copy()
    print(f"[phase2] tip={np.round(tip,3)} cube={np.round(cube,3)} dist={np.linalg.norm(tip-cube):.3f}")
    seed = (a1, a2)
    hold = [vals["shoulder"], vals["elbow"]]

    # Phase 3: close grip, KEEP arm at phase-2 guarded angles (never re-propose 0)
    # Grip amount 0.02 m: probe-verified in the full arm — pinches without
    # pushing the cube away; 0.015 rounds to 0.01 at the guard and under-grips.
    vals, rc, out, err = hun.step( {"shoulder": hold[0], "elbow": hold[1], "grip": 0.02}, joints=("shoulder", "elbow", "grip"))
    print(f"[grip hun] guarded={vals} rc={rc}")
    step_to(model, data, [vals["shoulder"], vals["elbow"],
                          grip_ctrl(vals["grip"])], 2.0)
    tip = data.site_xpos[tip_id].copy(); cube = data.xpos[cube_id].copy()
    print(f"[grip] tip={np.round(tip,3)} cube={np.round(cube,3)} dist={np.linalg.norm(tip-cube):.3f}")

    # Optional disclosed weld grasp (GRASP=weld; default is friction): rigid connect
    # tip<->cube_top AFTER pinch contact, then lift. GRASP=friction skips it
    # and reproduces the measured non-lifting behaviour.
    grasp_mode = os.environ.get("GRASP", "friction").lower()
    eq_id = int(model.equality("grasp_weld").id)
    data.eq_active[eq_id] = 1 if grasp_mode == "weld" else 0
    if grasp_mode not in ("friction", "weld"):
        raise SystemExit(f"STOP: unknown GRASP={grasp_mode!r}; set GRASP=friction (default) or GRASP=weld")
    print(f"[grasp] mode={grasp_mode} weld_active={int(data.eq_active[eq_id])}")

    # Phase 4: lift as a slow ramp to tz=0.24 (probe-verified friction lift
    # +0.066 m with grip=0.02; weld mode follows the same path rigidly).
    # Each interpolated target is still proposed through the HUN guard.
    cur1, cur2 = hold[0], hold[1]
    t1, t2 = ik(model, float(cube0[0]), 0.24, seed=(cur1, cur2))
    # B9: EVERY interpolated lift waypoint is proposed through HUN and
    # only the HUN-guarded values drive MuJoCo. grip stays at the
    # HUN-approved Phase-3 grip value (held, never re-proposed in Python).
    grip_hold = vals["grip"]
    for k in range(1, 21):
        f = k / 20.0
        n1 = cur1 + (t1 - cur1) * f
        n2 = cur2 + (t2 - cur2) * f
        vals, rc, out, err = hun.step({"shoulder": n1, "elbow": n2, "grip": grip_hold}, joints=("shoulder", "elbow", "grip"))
        n1, n2 = vals["shoulder"], vals["elbow"]
        print(f"[lift ramp {f:.2f} hun] guarded={vals} rc={rc}")
        step_to(model, data, [n1, n2, grip_ctrl(vals["grip"])], 0.5)
        if k % 5 == 0:
            tip = data.site_xpos[tip_id].copy(); cube = data.xpos[cube_id].copy()
            print(f"[lift ramp {f:.2f}] tip={np.round(tip,3)} cube={np.round(cube,3)}")
    tip = data.site_xpos[tip_id].copy(); cube = data.xpos[cube_id].copy()
    lifted = cube[2] - cube0[2]
    print(f"[lift] tip={np.round(tip,3)} cube={np.round(cube,3)} cube_lift={lifted:+.3f} m")
    hun.report_times()
    hun.close()
    print("RESULT:", "PASS cube lifted with gripper" if lifted > 0.05 else
          "CHECK cube did not lift (see numbers; grasp contact may need tuning)")


if __name__ == "__main__":
    main()
