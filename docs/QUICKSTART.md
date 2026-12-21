# Quickstart: block an unsafe AI command in 10 minutes

You have an AI model that proposes joint targets, and you want a fixed set of rules between it and the motors. In this guide you write those rules in a TOML file, the **policy**, and HUN's engine checks every target against it. You do not need to learn the HUN language.

```text
AI targets + sensor readings  ->  HUN engine + your policy  ->  positions for the motors
```

Everything here is a simulation. The "AI" is a short script of targets, some of them bad on purpose.

## What you need

- Git and [Rust](https://rustup.rs) 1.100.1 or later. If you already have Rust, run `rustup update` first: an older version stops the build
- Python 3.11 or later. The examples use only its standard library
- For step 4 only: a C++17 compiler

The commands are for Linux. [Windows](#windows) and [measured times](#how-long-it-takes) are at the end.

## 1. Get the code and build the engine

```bash
git clone https://github.com/muf-finen/hun-lang.git
cd hun-lang
cargo build --release
```

The build makes a shared library, `target/release/libhun_interp.so`. The examples load it through the C ABI in [`include/hun.h`](../include/hun.h).

## 2. See an unsafe command blocked

```bash
python3 examples/python/policy_demo.py
```

```text
Round 1: safe targets
  joint     AI target  result  motor     reason
  shoulder  0.05       PASS    0.05rad
  elbow     -0.05      PASS    -0.05rad
  gripper   0.06       PASS    0.06m

Round 2: the AI sends an unsafe shoulder target
  joint     AI target  result  motor     reason
  shoulder  9.9        REJECT  0.05rad   line 10: joint 'shoulder' exceeds ratelimit (per-round travel cap)
  elbow     -0.1       PASS    -0.1rad
  gripper   0.05       PASS    0.05m

Round 3: the AI sends a NaN and a target outside the limits
  joint     AI target  result  motor     reason
  shoulder  0.1        PASS    0.1rad
  elbow     nan        REJECT  -0.1rad   line 11: joint 'elbow' value is not finite
  gripper   0.5        REJECT  0.05m     line 12: joint 'gripper' value 0.5 out of range [0, 0.08] (limits)

Round 4: the grip force sensor fails (NaN)
  joint     AI target  result  motor     reason
  shoulder  0.15       PASS    0.15rad
  elbow     -0.15      PASS    -0.15rad
  gripper   0.04       HOLD    0.05m     missing sensor

Round 5: the sensor is back, the AI answers for one joint only
  joint     AI target  result  motor     reason
  shoulder  -          NONE    0.15rad
  elbow     -          NONE    -0.15rad
  gripper   0.04       PASS    0.04m

```

**Round 2 is the blocked command.** The AI asks for 9.9 rad. The policy lets the shoulder travel at most 0.1 rad per round, so the engine rejects the target and the shoulder stays at 0.05 rad. The other two joints still move. In round 3 a NaN and a target outside the limits are rejected in the same way.

**Round 4 is the sensor loss.** The grip force reading is NaN, which HUN treats as no reading. The gripper depends on that sensor, so it holds its position, although its target was fine.

| Result | Meaning |
|---|---|
| `PASS` | The target passed every check and is the new motor position |
| `REJECT` | The target failed a check. The reason says which |
| `HOLD` | The joint may not move this round, for example because a sensor it needs has no reading |
| `NONE` | No target was sent for this joint, so it stays where it is |

There is no "clamp" result. HUN never cuts a bad target down to the nearest limit, because the caller would not see that its command was changed ([`DECISIONS.md`](../DECISIONS.md), D5). A bad target is always a `REJECT`.

The line numbers in the reasons point into the HUN program that the example makes from the policy. Step 4 shows how to save that program.

## 3. Change the policy

The rules are in [`examples/policy/pick_arm.toml`](../examples/policy/pick_arm.toml). This is the gripper:

```toml
[joints.gripper]       # opening between the fingers
unit = "m"
lo = 0.0
hi = 0.08
requires = ["grip_force"]
```

Round 3 rejected a gripper target of 0.5 m because `hi` is 0.08. Make a copy with a wider limit and run the same targets again:

```bash
sed 's/hi = 0.08/hi = 0.6/' examples/policy/pick_arm.toml > target/my_policy.toml
python3 examples/python/policy_demo.py --policy target/my_policy.toml | grep -A 4 "Round 3"
```

```text
Round 3: the AI sends a NaN and a target outside the limits
  joint     AI target  result  motor     reason
  shoulder  0.1        PASS    0.1rad
  elbow     nan        REJECT  -0.1rad   line 11: joint 'elbow' value is not finite
  gripper   0.5        PASS    0.5m
```

The gripper target now passes. The code did not change, only the policy.

| Setting | Meaning |
|---|---|
| `lo`, `hi` | The smallest and largest allowed target, in the joint's `unit` |
| `ratelimit` | The largest travel in one control round, not per second. Leave it out for no cap |
| `requires` | The sensors that must have a reading before this joint may move |
| `hold` | What a joint does when it is not allowed to move. `"keep"`: it keeps its last position. `"zero"`: a joint without a `ratelimit` goes to 0, and a joint with one keeps its position |

A policy with a mistake in it, such as `lo` above `hi` or an unknown unit, is refused before the first round.

## 4. The same from C++

A C++ host reads the HUN program made from the policy, so it needs no TOML parser and no Python at run time. Write that program once, then build and run [`examples/cpp/policy_demo.cpp`](../examples/cpp/policy_demo.cpp):

```bash
python3 examples/python/policy_demo.py --emit-hun target/pick_arm.hun
c++ -std=c++17 examples/cpp/policy_demo.cpp -Iinclude \
    -Ltarget/release -lhun_interp -Wl,-rpath,"$PWD/target/release" \
    -o target/policy_demo
./target/policy_demo target/pick_arm.hun | grep -A 4 "Round 2"
```

```text
Round 2: the AI sends an unsafe shoulder target
  joint     AI target  result  motor     reason
  shoulder  9.9        REJECT  0.05rad   line 10: joint 'shoulder' exceeds ratelimit (per-round travel cap)
  elbow     -0.1       PASS    -0.1rad
  gripper   0.05       PASS    0.05m
```

The full output is the same as in Python:

```bash
diff <(python3 examples/python/policy_demo.py) <(./target/policy_demo target/pick_arm.hun) && echo "same output"
```

```text
same output
```

Run the `--emit-hun` command again whenever you change the policy.

## Use it in your own control loop

The class `Engine` in [`policy_demo.py`](../examples/python/policy_demo.py) is the part to copy. The C++ file has the same class.

1. Open one session with your policy and the measured start position of every joint.
2. In each control round, call `step(targets, sensors)` once. Leave out a joint that has no target and a sensor that has no reading.
3. Send the positions that `step` returns to the motors. Never send the AI targets.
4. If `step` raises an error, stop the robot. After a trap the session stays locked and accepts no more rounds.

## What this does not do

- It does not replace an emergency stop, torque limits in the drive, or a watchdog. If your program stops calling `step`, HUN does nothing, so keep a command timeout in the driver.
- `requires` checks that a reading exists, not that it is sensible. A sensor stuck at an old value passes.
- With `hold = "keep"`, a lost sensor holds only the joints that list it, as round 4 shows. If losing a sensor must hold several joints, list it in `requires` for each of them.
- The engine has 2 ms for its checks in each round. If it takes longer, for example on a busy computer, the new targets of that round are dropped and every joint shows `HOLD` with the reason `reflex overrun`. This is not hard real-time control.
- The engine cannot tell an AI target from a value your own code computed. It checks every target in the same way.
- The step from TOML to HUN is a prototype in `measure/policy/` ([`DECISIONS.md`](../DECISIONS.md), D95), and its place and form may change.

[`SAFETY_CONTRACT.md`](../SAFETY_CONTRACT.md) lists what HUN guarantees, and [`KNOWN_ISSUES.md`](../KNOWN_ISSUES.md) lists the known gaps.

## Windows

In PowerShell, steps 1 and 2 are:

```powershell
git clone https://github.com/muf-finen/hun-lang.git
cd hun-lang
cargo build --release
python examples\python\policy_demo.py
```

The output is the same as in step 2. For the C++ example, open the "x64 Native Tools Command Prompt for VS 2022" in the `hun-lang` folder:

```bat
python examples\python\policy_demo.py --emit-hun target\pick_arm.hun
cl /std:c++17 /EHsc /Iinclude examples\cpp\policy_demo.cpp /Fotarget\ /Fetarget\release\policy_demo.exe /link target\release\hun_interp.dll.lib
target\release\policy_demo.exe target\pick_arm.hun
```

The program is written to `target\release` because Windows looks for `hun_interp.dll` next to it.

## How long it takes

Measured once on 2026-12-21, from an empty folder, on Ubuntu 24.04 under WSL with 4 cores of an AMD Ryzen 9 8940HX. Installing Rust, Python and the compiler is not included, and your network and computer will give other numbers.

| Command | Time |
|---|---|
| `time git clone -q https://github.com/muf-finen/hun-lang.git` | 4.9 s |
| `time cargo build --release` | 5.2 s |
| `time python3 examples/python/policy_demo.py` | 0.04 s |
| `time c++ ...` (the build line of step 4) | 0.6 s |

`tests/policy_examples.rs` runs the commands of steps 2 to 4 and compares their output with this page: `cargo test --test policy_examples`.
