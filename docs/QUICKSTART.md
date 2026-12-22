# Quickstart: block an unsafe AI command in 10 minutes

[All documents](README.md)

You have an AI model that proposes joint targets, and you want a fixed set of rules between it and the motors. In this guide you write those rules in a TOML file, the **policy**. The `hun-interp` tool checks the file, and HUN's engine checks every target against it. You do not need to learn the HUN language.

```text
AI targets + sensor readings  ->  HUN engine + your policy  ->  positions for the motors
```

Everything here is a simulation. The "AI" is a short script of targets, some of them bad on purpose.

## What you need

- Git and [Rust](https://rustup.rs) 1.100.1 or later. If you already have Rust, run `rustup update` first: an older version stops the build
- For steps 3 and 4: Python 3.11 or later. The example uses only its standard library
- For step 5: a C++17 compiler

The policy itself needs neither: `hun-interp` reads it.

The commands are for Linux. [Windows](#windows) and [measured times](#how-long-it-takes) are at the end.

## 1. Get the code and build the engine

```bash
git clone https://github.com/muf-finen/hun-lang.git
cd hun-lang
cargo build --release
```

The build makes two things: the `hun-interp` tool, and a shared library, `target/release/libhun_interp.so`. The examples load the library through the C ABI in [`include/hun.h`](../include/hun.h).

## 2. Compile the policy

The rules for a small simulated arm are in [`examples/policy/pick_arm.toml`](../examples/policy/pick_arm.toml). Turn them into a program that the engine can run:

```bash
target/release/hun-interp policy compile examples/policy/pick_arm.toml -o target/pick_arm.hun
```

```text
COMPILED target/pick_arm.hun
```

Run this command again whenever you change the policy.

## 3. See an unsafe command blocked

```bash
python3 examples/python/policy_demo.py --policy target/pick_arm.hun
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
| `NONE` | No target was sent for this joint. A position joint stays where it is; a speed joint that has a value is commanded 0, and one that never had a value stays unset |

There is no "clamp" result. HUN never cuts a bad target down to the nearest limit, because the caller would not see that its command was changed ([`DECISIONS.md`](../DECISIONS.md), D5). A bad target is always a `REJECT`.

The line numbers in the reasons point into the compiled program, `target/pick_arm.hun`, not into the TOML file.

## 4. Change the policy

This is the gripper in `pick_arm.toml`:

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
target/release/hun-interp policy compile target/my_policy.toml -o target/my_policy.hun
python3 examples/python/policy_demo.py --policy target/my_policy.hun | grep -A 4 "Round 3"
```

```text
COMPILED target/my_policy.hun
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
| `ratelimit` | The largest travel in one control round, not per second. Leave it out for no cap. The `lo`..`hi` of a speed joint (`rad/s`, `m/s`) must contain 0, and its `ratelimit`, if any, must be at least the larger of `-lo` and `hi`, so that HUN can set it to 0 in one round |
| `requires` | The sensors that must have a reading before this joint may move |
| `hold` | What a joint does when it is not allowed to move. `"keep"`: it keeps its last position. `"zero"`: a joint without a `ratelimit` goes to 0, and a joint with one keeps its position. A speed joint under either: once it has a value, HUN commands 0 in every round that releases no command for it, so send its target every round. 0 does not stop a robot whose host has stopped stepping; the drive needs its own command timeout |

A policy with a mistake in it does not compile. `policy check` looks for mistakes without writing a file. Here `ratelimit` is misspelt, which would otherwise leave the shoulder and the elbow without a cap:

```bash
sed 's/ratelimit/ratelimt/' examples/policy/pick_arm.toml > target/bad_policy.toml
target/release/hun-interp policy check target/bad_policy.toml 2>&1 || echo "exit code $?"
```

```text
COMPILE_ERROR
target/bad_policy.toml: line 17: unknown key "ratelimt": a joint has unit, lo, hi, ratelimit and requires
exit code 2
```

The tool stops at the first mistake. It prints `CHECK OK` and exits with 0 when it finds none.

## 5. The same from C++

[`examples/cpp/policy_demo.cpp`](../examples/cpp/policy_demo.cpp) reads the program from step 2, so it needs no TOML parser and no Python:

```bash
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
diff <(python3 examples/python/policy_demo.py --policy target/pick_arm.hun) <(./target/policy_demo target/pick_arm.hun) && echo "same output"
```

```text
same output
```

## Use it in your own control loop

The class `Engine` in [`policy_demo.py`](../examples/python/policy_demo.py) is the part to copy. The C++ file has the same class.

1. Open one session with the compiled policy and the measured start position of every joint.
2. In each control round, call `step(targets, sensors)` once. Leave out a joint that has no target and a sensor that has no reading.
3. Send the positions that `step` returns to the motors. Never send the AI targets.
4. If `step` raises an error, stop the robot. After a trap the session stays locked and accepts no more rounds.

## What this does not do

- It does not replace an emergency stop, torque limits in the drive, or a watchdog. If your program stops calling `step`, HUN does nothing, so keep a command timeout in the driver.
- `requires` checks that a reading exists, not that it is sensible. A sensor stuck at an old value passes.
- With `hold = "keep"`, a lost sensor holds only the joints that list it, as round 4 shows. If losing a sensor must hold several joints, list it in `requires` for each of them.
- The engine has 2 ms for its checks in each round. If it takes longer, for example on a busy computer, the new targets of that round are dropped and every joint shows `HOLD` with the reason `reflex overrun`. This is not hard real-time control.
- The engine cannot tell an AI target from a value your own code computed. It checks every target in the same way.
- The policy format is new ([`DECISIONS.md`](../DECISIONS.md), D95 and D97) and HUN is alpha, so the format may still change.

[`SAFETY_CONTRACT.md`](../SAFETY_CONTRACT.md) lists what HUN guarantees, and [`KNOWN_ISSUES.md`](../KNOWN_ISSUES.md) lists the known gaps.

## Windows

In PowerShell, steps 1 to 3 are:

```powershell
git clone https://github.com/muf-finen/hun-lang.git
cd hun-lang
cargo build --release
target\release\hun-interp.exe policy compile examples\policy\pick_arm.toml -o target\pick_arm.hun
python examples\python\policy_demo.py --policy target\pick_arm.hun
```

The output is the same as in steps 2 and 3, apart from the `\` in the file name. For the C++ example, open the "x64 Native Tools Command Prompt for VS 2022" in the `hun-lang` folder:

```bat
cl /std:c++17 /EHsc /Iinclude examples\cpp\policy_demo.cpp /Fotarget\ /Fetarget\release\policy_demo.exe /link target\release\hun_interp.dll.lib
target\release\policy_demo.exe target\pick_arm.hun
```

The program is written to `target\release` because Windows looks for `hun_interp.dll` next to it.

## How long it takes

Measured once on 2026-12-21, from an empty folder, on Ubuntu 24.04 under WSL with 4 cores of an AMD Ryzen 9 8940HX. Installing Rust, Python and the compiler is not included, and your network and computer will give other numbers.

| Command | Time |
|---|---|
| `time git clone -q https://github.com/muf-finen/hun-lang.git` | 1.5 s |
| `time cargo build --release` | 4.8 s |
| `time target/release/hun-interp policy compile examples/policy/pick_arm.toml -o target/pick_arm.hun` | 0.002 s |
| `time python3 examples/python/policy_demo.py --policy target/pick_arm.hun` | 0.02 s |
| `time c++ ...` (the build line of step 5) | 0.55 s |

`tests/policy_examples.rs` runs the commands of steps 2 to 5 and compares their output with this page: `cargo test --test policy_examples`.
