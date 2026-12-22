# Simulation demos and their pictures

| File | What it does |
|---|---|
| `mujoco_pick2.py` | The pick demo: HUN guards each waypoint, MuJoCo simulates the arm. CI runs it without a display |
| `render_pick2.py` | Draws `pick2_sheet.png` from a finished pick run |
| `render_keepout.py` | Draws `keepout_sheet.png`: a move HUN refuses at a keep-out zone and a detour it accepts |
| `sim_visuals.py` | The look of both pictures. Drawing only |
| `test_sim_visuals.py`, `test_sim_pictures.py` | Check that the pictures show what the simulation and HUN produced. No GPU needed |
| `tamper_check.py` | Breaks the drawing code on purpose, in memory, and reports which breaks the tests notice |

## Set up and draw

Needs Rust (see the main README) and Python 3.11 or later. From the repository root, on Windows:

```powershell
cargo build --release
python -m venv .venv
.venv\Scripts\python -m pip install mujoco==4.2.0 pillow==13.0.0
.venv\Scripts\python demo\render_pick2.py
.venv\Scripts\python demo\render_keepout.py
Copy-Item demo\pick2_sheet.png docs\assets\pick2_sheet.png
```

On Linux use `.venv/bin/python` and `cp`. The last line is the website's copy; the two files must be the same. `docs/index.html` crops that picture by percentages, so a new sheet size needs new percentages there.

Drawing needs OpenGL, for MuJoCo's Filament renderer. The committed pictures were made on a Windows PC with a graphics card; the table below says where else drawing works. Two runs on one machine differ by at most 1 of 255 in a few pixels. Another graphics card may differ more.

```powershell
.venv\Scripts\python -m unittest discover -s demo -p "test_*.py"
.venv\Scripts\python demo\tamper_check.py
```

The picture tests and drawing a picture are two different things. The tests run the whole drawing code, but with the graphics backend replaced by a stand-in, and check what the renderer would be given. They need no GPU and no display, and say nothing about the finished image. Drawing uses the real renderer.

| Where | Picture tests | Drawing both sheets |
|---|---|---|
| Windows PC with a graphics card | pass | works |
| GitHub's Windows machine, no GPU | pass | crashes with an access violation (0xC0000005) and no message; the cause is not known |
| GitHub's Linux machine, no GPU, virtual display | pass | works, with software OpenGL (Mesa llvmpipe) |
| GitHub's Linux machine, no GPU, no display | pass | fails: "Failed to open X display" |
| macOS | not tried | not tried |

The GitHub rows come from [one trial run](https://github.com/muf-finen/hun-lang/actions/runs/51195376201) on 2026-12-23 with MuJoCo 4.2.0. On Linux, `xvfb-run -a` gives the virtual display. The sheets drawn there show the same robot, scene and numbers; the text is slightly narrower, so they are not pixel for pixel the same.

In regular CI, the Windows job `mujoco-friction-demo` runs all picture tests and fails if one is skipped. The Linux job `gate-linux` has no MuJoCo and skips them. No regular CI job draws the pictures, so a person has to look at them after a change.

## What is drawn but not checked

**The pick arm.** The physics uses one box or capsule per body. These parts are drawn only: base plate, column, fork, joint covers, hubs, collars, bolts, gripper housing and finger carriers. They reach up to 191 mm outside the physics shapes, because the physics has nothing between the base and the shoulder joint. They have no mass and touch nothing. In this demo HUN checks each joint's limits. It does not check collisions, neither of these parts nor of the physics shapes. `render_pick2.py --compare DIR` draws the physics shapes next to the picture.

**The keep-out arm.** HUN checks a body of 0.05 m around the line through the joints (`radius` in `examples/keepout/arm6.toml`). During a move it checks a wider one, 0.06 m: the nominal 0.05 m, plus 0.005 m for how far the arm may lag (`track`), plus half of the 0.01 m between two checked poses (`step`). The red body in the picture is the 0.06 m one. The arm is drawn inside the 0.05 m body.

**The pedestal under the keep-out arm is not known to HUN.** It is drawn so that the arm does not float. It is not in the URDF and not in the policy, so HUN does not check the arm against it and accepts moves into it. In a sample of 14,156 random poses that the zones allow, the arm met the pedestal in 208. One such move is a test (`test_hun_would_accept_a_move_into_the_pedestal`). The moves in the picture stay clear of the pedestal, which is a test too.

The picture shows a keep-out check against the boxes in one policy. It does not show collision safety for a whole cell. For that, a policy has to name every object the arm can reach, and the limits in [`KNOWN_ISSUES.md`](../KNOWN_ISSUES.md) still apply.

## Why the lift heights changed

The first pick picture gave cube heights of 0.168 m and 0.230 m. Today's gives 0.184 m and 0.240 m. The new look has no part in that: three earlier changes to the demo do. The first picture was kept while they were made.

| Revision | Change | Lift 1 | Lift 2 |
|---|---|---:|---:|
| `84f2d57` (2026-12-12) | The first picture | 0.168 m | 0.230 m |
| `6065a01` (2026-12-12) | Stiffer contacts for floor, cube and fingers, more cube friction | 0.169 m | 0.239 m |
| `a7107f6` (2026-12-12) | Softer motors: shoulder gain 20000 to 1500, gripper gain 3000 to 800 | 0.183 m | 0.241 m |
| `2f47604` (2026-12-20) | Motor values read exactly (H-12), no longer rounded to 2 decimals | 0.184 m | 0.240 m |

- **Contacts.** The arm reaches the same pose, but the cube sits differently in the gripper: up to 9.5 mm higher.
- **Motor gains.** With the weld on, the softer shoulder settles 0.02 rad from its target, before 0.002 rad. That leaves the gripper 5 to 7 mm higher.
- **Exact values.** Rounding moved each joint target by up to 0.005 rad, about 1 mm at the cube.

Measured by running the storyboard's commands (grip 0.03 m, weld on after the pinch, targets 0.20 m and 0.26 m) on the physics model of each revision, with motor values read the way that revision read them. The 0.183 m lift that the demo itself reports in weld mode is another run: other grip, other target, and a lift rather than a height.
