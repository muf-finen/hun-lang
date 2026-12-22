<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/banners/hero-dark.svg">
    <img src="assets/banners/hero-light.svg" width="100%" alt="HUN. AI can suggest the motion. Only the guard can command it. Two joints from one round of the policy demo: the AI asks for shoulder 9.9 rad, guard() rejects it because it is over the travel cap for one round, and the motor stays at 0.05 rad. The AI asks for elbow -0.1 rad, it passes, and the motor moves to -0.1 rad.">
  </picture>
</p>

HUN is a programming language and a policy engine for robot control. In the language, AI output cannot reach a motor without passing a guard, and a value that fails the guard is rejected and reported, never quietly corrected. The name is Thai: หุ่น (*hun*) means robot.

<p>
  <a href="https://github.com/muf-finen/hun-lang/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/muf-finen/hun-lang/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/muf-finen/hun-lang/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/muf-finen/hun-lang?color=0B62B0&labelColor=17191C"></a>
  <img alt="Status: alpha, simulation only" src="https://img.shields.io/badge/status-alpha%2C%20simulation%20only-FFC400?labelColor=17191C">
  <img alt="Dependencies: none (Rust std only)" src="https://img.shields.io/badge/deps-none%20(std%20only)-4A5157?labelColor=17191C">
  <a href="#license"><img alt="License: MIT or Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-4A5157?labelColor=17191C"></a>
</p>

**[Quick start](#quick-start)** · **[Policy file in 10 minutes](docs/QUICKSTART.md)** · **[Documentation](#documentation)** · **[Evidence](#evidence)** · **[Website](https://muf-finen.github.io/hun-lang/)**

> [!IMPORTANT]
> HUN is **alpha (0.x) and simulation-only**. Its guarantees are language-level properties, each backed by a named test in [`SAFETY_CONTRACT.md`](SAFETY_CONTRACT.md). It is not hard real-time, and it does not replace a hardware e-stop, driver torque limits or an independent watchdog.

## Why HUN exists

An AI model can propose where a robot arm should go. It can also answer with a NaN, a target outside the joint's range, a value meant for another joint, or nothing at all. General-purpose languages do not check for any of this, and each case can move a robot.

HUN checks it in the language itself. A value from an AI model has the type `Untrusted`, and there is one way to command a motor: `set j = guard(x, j)`.

## How it works

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/diagrams/trust-boundary-dark.svg">
    <img src="assets/diagrams/trust-boundary-light.svg" width="100%" alt="The trust boundary. ai() gives an Untrusted value through propose in think, or Missing. It is read only under present() in reflex, unwrapped with unwrap_untrusted, which keeps it bound to its joint and usable once, and must pass guard(x, j) before set j. guard checks finite, unit, limits and rate cap. A failed guard is REJECT, exit 3, and HOLD applies. Any other route to a motor is COMPILE_ERROR, exit 2.">
  </picture>
</p>

Yellow is a value nobody has checked. Blue is a value that passed `guard()`. Red is a command that was stopped. The diagrams, the website and the logo all use these three colours the same way.

## What it checks

| Failure in robot code | What HUN does | When |
|---|---|---|
| **Units mixed up**: radians added to seconds, degrees read as radians | Units are types. `0.5rad + 2.0s` does not compile; `2.0N * 3.0m` is `6.00J`. Conversions go only through `to_rad`, `to_deg`, `to_m` and `to_mm` | Compile time |
| **A bad value reaches a motor**: NaN, infinity, out of range, too far in one round | `guard()` checks finiteness, unit, limits and the per-round rate cap. A failure is a counted reject with a reason. Values are never clipped | Every command |
| **A safe-looking move hits something**: every joint stays inside its limits, but the arm sweeps through a table | Optional keep-out zones: the policy names the robot's URDF and boxes the arm must not enter. HUN checks the whole move between rounds against a model of the arm and releases nothing if the model would enter a box. It is a check on the model; it holds for the real robot only under the five conditions in `SAFETY_CONTRACT.md` (N16) | Every round |
| **Model output drives an actuator** | AI values follow `propose → present → unwrap_untrusted → guard → set`. They stay bound to the joint they were proposed for, through arithmetic, functions and control flow | Compile time |
| **A planner blocks or moves motors** | `think`, the slow planner, may only propose. It can never set a motor, directly or through a `fn`. Motors are set by `reflex` (deadline-bound, no `ai()`, only bounded loops), by `main` and by the `fn`s they call | Compile time |
| **A missing reading becomes `0.0`** | Sensors and proposals are `Value \| Missing` and can be used only inside `present(...)`. No answer means `Missing`, never an invented zero | Compile time |
| **Stopping drops the load** | On a reject or a trap the robot holds. `hold: keep`, the default, keeps the last guarded position. `hold: zero` is opt-in per robot. A speed joint (`rad/s`, `m/s`) is not kept: in a session, once it has a value, it is commanded 0 in every round that releases no command for it (limits: SAFETY_CONTRACT N17), so the host must send its speed every round (D103, next release) | On failure |

A second command to the same joint in one round is recorded as `MULTI_SET` and the last one wins. It is rejected when an AI value and a plain value cross.

## Two ways to use it

| | Policy file | HUN language |
|---|---|---|
| **You write** | A TOML file with each joint's unit, limits, rate cap and required sensors | A `.hun` program with `think` and `reflex` |
| **Your control loop stays in** | Python, C++ or any language that can call the C ABI | HUN, or a Rust host through the typed API |
| **What is checked** | Every target the host sends: finite, limits, rate cap, required sensors | All of that, plus the compile-time rules for units, missing values and AI provenance |
| **What is not** | HUN cannot tell an AI value from a host value, so the provenance rules (S4 to S7) do not protect host code | Host code in the same process is trusted. HUN is not a sandbox |
| **State** | Experimental, since v0.13.0. New work goes here | Works and is tested. Growing the language is paused |
| **Start with** | [`docs/QUICKSTART.md`](docs/QUICKSTART.md) | [`AUTHOR_GUIDE.md`](AUTHOR_GUIDE.md) |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/diagrams/policy-file-dark.svg">
    <img src="assets/diagrams/policy-file-light.svg" width="100%" alt="Policy file. Once, before the robot runs, hun-interp policy compile turns pick_arm.toml into pick_arm.hun. Every control round, your loop in Python or C++ sends targets and sensor readings to HUN's engine through the C ABI, which answers PASS, REJECT, HOLD or NONE for each joint and returns the positions for the motors. In this mode HUN cannot tell an AI value from a value your code computed.">
  </picture>
</p>

The policy file is where the project is going, because of [a benchmark result that missed its target](#the-benchmark-that-changed-the-direction) (decisions D83 and D95). It adds deployment properties, such as one engine for every host language and errors that name the line in the policy file. It has not been measured to add safety beyond a guard library. A policy can also name the robot's URDF and boxes the arm must keep out of; see `examples/keepout/` and SPEC section 13.

## The idea in one example

This program asks a model where the shoulder should go, and moves it only if the answer passes the guard (abridged from [`examples/pick.hun`](examples/pick.hun)):

```hun
think plan() -> dimensionless {
  deadline 0.1s
  propose shoulder = ai("pick the box")      // Untrusted, or Missing if no answer
  return 0.0
}

reflex control() -> rad {
  deadline 0.002s
  if present(proposal_shoulder) {            // required before the value can be read
    set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)
  }
  return 0.0rad
}
```

**Unguarded, it does not compile.** This is the model wired straight to the motor ([`examples/bad_direct_ai.hun`](examples/bad_direct_ai.hun)):

```hun
main {
  set shoulder = ai("pick the box")
}
```

```text
$ hun-interp examples/bad_direct_ai.hun
COMPILE_ERROR
HIR effect check: line 15: set needs Guarded<T> from guard(..., shoulder), got Unknown [hint: route the value through guard(...): set <joint> = guard(<value>, <joint>)]
```

**Guarded but out of range, it is rejected at run time.** The output gives the reason, and the robot holds its last guarded pose:

```text
$ hun-interp examples/pick_phases.hun --rounds 1 --ai shoulder=9.9
0.75rad
6.00J
REJECT_REASON line 14: joint 'shoulder' value 9.9 out of range [-3, 3] (limits)
HOLD(keep) (missing sensor)
REJECT
rejects=1 overruns=0
```

## Architecture

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/diagrams/toolchain-dark.svg">
    <img src="assets/diagrams/toolchain-light.svg" width="100%" alt="Toolchain. file.hun goes through the lexer, the parser, the checker (units and provenance) and the HIR gate (effects and AI value flow). Any failure is COMPILE_ERROR, exit 2, and the program never runs. The checked HIR runs in the interpreter (command line, Rust library, C ABI), or --compile turns it into Rust that rustc builds. A run ends with OK, exit 0, REJECT, exit 3, or TRAP, exit 4.">
  </picture>
</p>

HUN has its own lexer, parser, unit and provenance checker, effect gate and interpreter, written in Rust with no dependencies outside `std` and no LLVM. The interpreter and the `--compile` transpiler (milestone M5, slice 1) share one checked intermediate representation, the HIR, so a program that fails the gate never runs on either path. The transpiler emits standalone Rust and is tested against the interpreter for byte-identical `--json` output.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/diagrams/control-round-dark.svg">
    <img src="assets/diagrams/control-round-light.svg" width="100%" alt="One control round. main runs once. Then every round runs think, which may only propose, and then reflex, which sets motors through guard. Ten late reflex rounds in a row trap the program. Deadlines are measured on the wall clock and counted, not enforced. Not hard real-time.">
  </picture>
</p>

## Safety model

[`SAFETY_CONTRACT.md`](SAFETY_CONTRACT.md) lists every property HUN guarantees, S1 to S21, and names the test for each one. A property without a test is not in the list. It also lists what HUN does not guarantee, N1 to N16, and what you must handle yourself.

| HUN guarantees, with a named test | HUN does not guarantee |
|---|---|
| Only `set j = guard(x, j)` reaches a motor (S1) | That the first command to a joint is rate-limited: there is no earlier position to measure from (N1) |
| NaN and infinity never reach a motor (S2) | Hard real-time. Deadlines are measured on a general-purpose OS (N4) |
| An AI value drives only the joint it was proposed for, once (S4 to S6) | That a sensor reading is true. A frozen sensor passes (N5) |
| `think` cannot move a motor (S7) | A sandbox. Host code in the same process is trusted (N3) |
| A missing reading is never treated as a value (S8) | Speed limits per second. `ratelimits` caps travel per round, so the host's loop rate matters unless the robot declares `min_period:` (N9) |
| A reject or a trap holds the robot; a speed joint with a value is commanded 0 instead (S12, D103; exceptions: N17) | A watchdog. If the host stops stepping, HUN does nothing, so keep a command timeout in the driver (N4) |
| With keep-out zones, no released move brings the model of the arm within the tracking margin of a zone, along the whole move (S21) | That the real arm misses the obstacle: that needs the model to match the robot, the controller to follow the path, and the obstacles to stay put (N16) |

Confirmed open gaps are in [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md).

## Evidence

Every result below comes with the command that reproduces it. Re-run the command before you quote a number.

### The benchmark that changed the direction

In the D2 hazard benchmark (2026-12-19), AI models wrote 120 programs for 20 tasks, half in HUN and half in Python with a small guard library. An automated oracle then counted the unsafe commands.

| | HUN | Python + guard library |
|---|---|---|
| Unsafe commands counted | **23** | **32** |
| Programs with at least one | 11 of 60 | 14 of 60 |

That is 28% fewer. **The target, set before the run, was 50%, so HUN missed it.** The per-program rates also overlap, so at this sample size there is no measured difference between the two. Every finding was a command sent while an input was absent, and a manual review after the run found none computed from the absent value.

The project therefore stopped growing the language and turned to the policy file. A second benchmark, with engineers who did not build HUN as the authors, is being prepared. Full method and results: [`docs/D2_HAZARD_RESULTS.md`](docs/D2_HAZARD_RESULTS.md).

### Tests and measurements

| Area | Result | Reproduce |
|---|---|---|
| Test suite | 447 tests pass at v0.13.0: library (including the C ABI), binary, author guide, CLI, fault injection, M5 differential, typed safety API, cube robot demo and doctest | `cargo test` |
| Frozen safety suites | 60 of 60 files match the expected outcome and exit code: 40 dangerous programs rejected, 20 safe programs accepted | [Reproduce the safety suites](#reproduce-the-safety-suites) |
| Adversarial programs | 110 of 110 red-team programs in `adversarial/` get their expected outcome, each run plain and with sensor and AI inputs: 81 rejected at compile time, 6 rejected by the guard, 5 trapped (2 of them only once the sensor input reaches the division), and 18 legal programs move their motors as expected | `cargo test --test adversarial_expected` |
| Fault injection | 24 tests feed a `Session` and the C ABI sensor dropouts, NaN and infinite values, overruns, runaway loops, malformed C ABI input and forged handles. No unguarded value reached a motor. Frozen sensors and small sign flips are recorded gaps | [`docs/FAULT_INJECTION.md`](docs/FAULT_INJECTION.md) |
| Policy file | The same policy enforced by HUN's engine and by the Python guard library gives the same motor values and reject counts: 22 policies, 4,400 random multi-round cases, 0 differences. `hun-interp policy compile` writes the same bytes as the prototype used in that run (D95, D97) | `cargo test --test policy_cli`, or `python3 measure/policy/parity_policy.py --lib target/release/libhun_interp.so --cases 200 --seed 1` after `cargo build --release` |
| Interpreter vs transpiler | Byte-identical `--json` on the 179-program corpus (examples, both safety suites, `adversarial/`), on Linux, macOS and Windows in CI | `cargo test --test m5_diff` |
| Differential fuzz | Generated programs with user functions, nested `return`/`break` and AI values in conditions, compared between interpreter and compiled binary. 150 cases on every PR. Its first runs found the bugs fixed as D55 and D57 | `scripts/diff_fuzz.py` |
| Fuzz and property smoke | 300 seeded fuzz cases end in controlled outcomes; 200 property cases, 0 failures | `scripts/fuzz-smoke.py`, `scripts/property_smoke.py` |
| Timing | A `Session` step has a median of 27 to 44 µs for the three benchmark programs, with tails in milliseconds on a general-purpose OS. Not real-time | [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) |
| ROS 2 demo, offline | 230 simulated ticks with a scripted fake AI: 34 rejected ticks, 11 with a missing sensor, 0 out-of-range commands reach the simulated arm | `python3 integrations/ros2/python/run_demo.py --check` |
| AI-authoring exam (M3) | On unseen problems, HUN 20/20 and Python 20/20 on each of sets 4, 7, 8 and 9. Equal scores, so this does not show that HUN is better than Python | `DECISIONS.md` D30 to D35. Raw results stay on the owner's machine |
| MuJoCo pick demo | A planar arm picks a cube with a friction grasp; every waypoint goes through the guard | `demo/mujoco_pick2.py` |

<p align="center">
  <img src="demo/pick2_sheet.png" alt="MuJoCo pick demo storyboard in four panels: the arm descends under guard, pinches the 70 mm cube, then lifts it to 0.184 m and 0.240 m with the weld constraint on." width="100%">
</p>

The demo is a simulation. The picture (`demo/render_pick2.py`) is drawn from a finished run in `GRASP=weld` mode. Its base plate, column, fork, joint covers, hubs, collars, bolts, gripper housing and finger carriers are drawn only: they are not in the physics, and HUN does not check them for collisions. A second picture shows [a keep-out refusal and an accepted detour](demo/keepout_sheet.png) (`demo/render_keepout.py`). HUN checks that arm against the boxes in its policy only. The pedestal in the picture is not one of them, so HUN would accept a move into it: the picture does not show collision safety for a whole cell. [`demo/README.md`](demo/README.md) has the setup, what is and is not checked, and why the lift heights differ from the first version of the picture. The friction grasp is sensitive to its parameters (see [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md)), and simulation results are not evidence of safety on physical hardware.

<details>
<summary>Grasp modes in the demo: weld and friction</summary>

<br>

The demo default is `GRASP=friction`: the cube is carried by finger contact friction only, and CI requires a positive measured lift. `GRASP=weld` is an alternative that, after the pinch, switches on a rigid MuJoCo `connect` constraint between the fingertip and the cube. It holds the cube by construction, so a lift in weld mode does not show that the grasp works. Compare the two with `GRASP=weld` and `GRASP=friction` (the interpreter and the guard path are the same in both). The history of the friction tuning is in the docstring of `demo/mujoco_pick2.py`.

</details>

### Reproduce the safety suites

From a fresh clone, with Rust 1.100.1 or later, Python 3.11 or later and, on Linux and macOS, a C++ compiler on `PATH`:

```bash
# Linux: the full project gate (cargo test, release build, both suites).
# CI runs this on every push (job gate-linux). It is written for macOS too,
# but CI does not run it there.
bash scripts/gate.sh
```

```powershell
# Windows: build, then check both suites against their expected outcomes.
cargo test
cargo build --release
python scripts\gate_suites.py target\release\hun-interp.exe
```

The last command prints `gate suites: 60/60 files match expected (outcome kind + exit code)` and exits 0. On Windows, `scripts\gate.cmd` runs the same checks, but it uses a Rust toolchain installed inside the repository (`.cargo` and `.rustup` in the repo root), so it fails on a fresh clone. `scripts/gate.sh` does not work on Windows: it looks for the binary without the `.exe` suffix.

## Quick start

You need [Rust](https://rustup.rs) 1.100.1 or later (`Cargo.toml` sets `rust-version`; run `rustup update` if yours is older). The crate has no dependencies.

```bash
git clone https://github.com/muf-finen/hun-lang.git
cd hun-lang
cargo build --release
```

Run two examples. The second one passes an AI proposal on the command line:

```text
$ ./target/release/hun-interp examples/hello.hun
6.00J
2.00m/s
OK
rejects=0 overruns=0

$ ./target/release/hun-interp examples/pick.hun --rounds 1 --ai shoulder=0.5
shoulder=0.5rad
HOLD(keep) (missing sensor)
OK
rejects=0 overruns=0
```

CI runs both examples, the rejected programs above and the out-of-range proposal on every push (`.github/workflows/ci.yml`, step *README example*).

**Next:** [block an unsafe command from Python or C++](docs/QUICKSTART.md) with a policy file in under 10 minutes, or [write your first HUN program](AUTHOR_GUIDE.md).

On Windows, one command builds and runs all the verified examples. It does not install Rust or change `PATH`:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\quickstart.ps1
```

### Install

| Option | How |
|---|---|
| Prebuilt binary | [Releases](https://github.com/muf-finen/hun-lang/releases/latest): `hun-interp-windows-x86_64.exe`, `hun-interp-linux-x86_64` and `hun-interp-macos-x86_64`, each with a `.sha256` file. Assets are built only after the release gate passes |
| Local install, Windows | `scripts\install-windows.ps1` copies the release build and examples to `%LOCALAPPDATA%\Programs\HUN`. No admin rights, no `PATH` or registry changes |
| Local install, Linux and macOS | `bash scripts/install-unix.sh` installs to `~/.local/share/hun`. No `sudo`, no `PATH` changes |

### Embed

| From | How |
|---|---|
| Rust | `hun_interp::safety` is the supported API (D61): `SafetyCore::load` checks a policy file, `SafetyController::step` returns a typed `StepReport` with the verdict, the guarded commands and the reasons. Not on crates.io yet; depend on the git repo. Lower-level `run_source` and `Session` stay available |
| C, C++ and Python | `include/hun.h`: `hun_run_json` returns the schema-v1 JSON (free it with `hun_free_string`). `examples/c_abi_consumer.py` calls it from Python with `ctypes`, in CI. For control loops, `examples/python/policy_demo.py` and `examples/cpp/policy_demo.cpp` use the session calls to enforce a policy file ([quickstart](docs/QUICKSTART.md)) |
| ROS 2 | `integrations/ros2/`: a bridge binary and a safety node that sit between an AI planner topic and a `ros2_control` command topic. Tested offline and against a stub `rclpy` in CI; not yet run on a real ROS 2 install in CI. See [its README](integrations/ros2/README.md) |

### Command line

```text
hun-interp <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]...
                      [--json] [--check] [--fmt] [--compile <out.rs>]
hun-interp policy check <file.toml>
hun-interp policy compile <file.toml> -o <out.hun>
hun-interp --help | --version
```

| Exit code | Meaning |
|---|---|
| `0` | OK |
| `2` | Compile error. The program never ran |
| `3` | Reject. A guard refused a value and HOLD applied |
| `4` | Trap. A runtime fault stopped the program and HOLD applied |
| `64` / `66` | Usage error / file cannot be read (missing, or not valid UTF-8) |
| `101` | The interpreter panicked. A bug, unless stdout was closed early; please report it |

`--json` prints one schema-v1 object. `--check` validates without running, and `--fmt` prints the canonical form. With `--json`, `--check` prints `"outcome":"ok"` and a last field `"check_only":true` that no other output has, so it cannot be mistaken for a run.

## Status

| | |
|---|---|
| **Implemented and tested** | Lexer, parser, unit and provenance checker, HIR effect gate, interpreter. CLI with `--json`, `--check`, `--fmt` and `--compile`. Typed Rust safety API and stateful `Session`. C ABI. `AiProvider` seam for a host-supplied model. Release binaries for Windows, Linux and macOS (x86-64) |
| **Experimental** | Policy files: `hun-interp policy check` and `policy compile` (D95, D97; since v0.13.0). ROS 2 bridge and safety node (offline and stub-tested only). `.hun → Rust` transpiler (M5 slice 1). macOS arm64 builds are tested weekly but not released |
| **Known gaps** | Index syntax `name[i]` is rejected by the lexer. An AI value can still influence another joint through timing (`overruns()`) and through `present(<joint>)`, which changes at most once per run (D53, D89). Deadlines are measured on the wall clock. `ratelimits` caps travel per control round, not per second, so the host's loop rate sets the real speed unless the robot declares `min_period:` (D67), which lets a `Session` reject steps that come too fast. A `Session` does nothing when the host stops stepping, so keep a command timeout in the driver. In-process host code is trusted: HUN is not a sandbox. Full list: [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md) |
| **Not available** | Native machine code, calling C libraries from HUN, multi-robot programs, a bundled AI model or API key, perception, memory and planning layers, hard real-time guarantees, any hardware support |

## Documentation

**Start here**

| Document | What it covers |
|---|---|
| [`docs/QUICKSTART.md`](docs/QUICKSTART.md) | Block an unsafe AI command with a policy file, from Python or C++, in under 10 minutes |
| [`AUTHOR_GUIDE.md`](AUTHOR_GUIDE.md) | How to write correct HUN. Every fenced example is run by `tests/author_guide_examples.rs` |
| [Website](https://muf-finen.github.io/hun-lang/) | Overview, examples and evidence |

**Look up the exact rule**

| Document | What it covers |
|---|---|
| [`SPEC.md`](SPEC.md) | The normative language specification |
| [`SAFETY_CONTRACT.md`](SAFETY_CONTRACT.md) | Each guaranteed property with its test, and what is explicitly not guaranteed |
| [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md) | Confirmed open gaps |
| [`integrations/ros2/README.md`](integrations/ros2/README.md) | The ROS 2 bridge, safety node and audit log |

**Check the evidence and the reasons**

| Document | What it covers |
|---|---|
| [`docs/D2_HAZARD_RESULTS.md`](docs/D2_HAZARD_RESULTS.md) | The hazard benchmark against Python and a guard library, and why the project changed direction |
| [`docs/GUARD_COMPARISON.md`](docs/GUARD_COMPARISON.md) | HUN against hand-written Rust and Python guards: correctness, speed, memory and code size |
| [`docs/FAULT_INJECTION.md`](docs/FAULT_INJECTION.md), [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) | Fault campaigns, and the timing of a `Session` step |
| [`DECISIONS.md`](DECISIONS.md), [`CHANGELOG.md`](CHANGELOG.md) | Every design decision with its reason, and the release history |

[`docs/README.md`](docs/README.md) lists every document in `docs/`, including the proposals and the measurement criteria.

## Roadmap

[`ROADMAP.md`](ROADMAP.md) is the single source for work order and exit criteria. Since 2026-12-18 integration comes first: growing the language is paused while HUN is made usable and measurable as a safety layer in existing robot stacks. Since 2026-12-20 that work goes into the policy file (D83, D95). The milestones below track the language; M6 has no code and stays paused.

| Milestone | State |
|---|---|
| M1 Language foundation | Passed at interpreter level |
| M2 Safety and effect system | Passed at interpreter level |
| M3 AI-native language | Passed: tied Python on unseen problems (exam set 4) |
| M4 Learning and evolution | First loop measured |
| M5 Native compiler | Slice 1 passed: `.hun → Rust`, no LLVM |
| M6 AI brain: perception, memory, planning | Measurement criteria approved; no code yet |
| M7 Robotics simulation | Pick demo in MuJoCo |
| M8 Advanced robotics | Not started |
| M9 Self-evolving ecosystem | Not started |

## Contributing

The most useful contribution is a program that gets past the guard, or a safe program that HUN rejects. Read [`CONTRIBUTING.md`](CONTRIBUTING.md) first. The rules that matter most:

- Never edit tests, expected outputs or gate files to make a check pass.
- Write the failing test first, and record language changes in `DECISIONS.md`.
- State a number only with the command that produced it.

The gate must pass before every commit: `bash scripts/gate.sh` on Linux, or the Windows commands in [Reproduce the safety suites](#reproduce-the-safety-suites).

**Security:** report a guard bypass or any other safety bug privately, as described in [`SECURITY.md`](SECURITY.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([`LICENSE-APACHE`](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([`LICENSE-MIT`](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

Releases up to and including v0.9.0 were published under the MIT license only, and they stay under it (D66).

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
