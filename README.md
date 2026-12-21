<p align="center">
  <img src="assets/banners/hero.svg" alt="HUN. Safety at the core, intelligence in motion. AI output is Untrusted and reaches a motor only through guard(); a failed guard is a REJECT and the robot holds." width="100%">
</p>

<p align="center">
  <a href="https://github.com/muf-finen/hun-lang/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/muf-finen/hun-lang/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/muf-finen/hun-lang/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/muf-finen/hun-lang?color=3FD6E8&labelColor=151A21"></a>
  <img alt="Status: alpha, simulation only" src="https://img.shields.io/badge/status-alpha%2C%20simulation%20only-F2B544?labelColor=151A21">
  <img alt="Dependencies: none (Rust std only)" src="https://img.shields.io/badge/deps-none%20(std%20only)-8B97A6?labelColor=151A21">
  <a href="#license"><img alt="License: MIT or Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-8B97A6?labelColor=151A21"></a>
</p>

<p align="center">
  <a href="https://muf-finen.github.io/hun-lang/"><b>Website</b></a> ·
  <a href="#quick-start"><b>Quick start</b></a> ·
  <a href="docs/QUICKSTART.md"><b>Policy file in 10 minutes</b></a> ·
  <a href="SPEC.md"><b>Spec</b></a> ·
  <a href="AUTHOR_GUIDE.md"><b>Author guide</b></a> ·
  <a href="SAFETY_CONTRACT.md"><b>Safety contract</b></a> ·
  <a href="ROADMAP.md"><b>Roadmap</b></a>
</p>

HUN is a programming language for robot control in which AI output cannot reach a motor without passing a guard.
Units are types, every motor command goes through `guard()`, and a value from an AI model is `Untrusted` until it has been checked, unwrapped and guarded for the one joint it was proposed for. A mistake that would move a robot the wrong way stops the program at compile time or shows up as a counted, reported reject.

HUN has its own lexer, parser, unit and provenance checker, effect gate and interpreter, written in Rust with no dependencies outside `std` and no LLVM. The name is Thai: หุ่น (*hun*) means robot.

> [!IMPORTANT]
> HUN is **alpha (0.x) and simulation-only**. Its guarantees are language-level properties, each backed by a named test in [`SAFETY_CONTRACT.md`](SAFETY_CONTRACT.md). It is not hard real-time, and it does not replace a hardware e-stop, driver torque limits or an independent watchdog.

### Where the project is going

In a benchmark run on 2026-12-19, an automated oracle counted 28% fewer unsafe commands from programs written in HUN than from the same tasks in Python with a small guard library (23 against 32). The bar set before the run was 50%, and the two arms' per-program rates overlap ([`docs/D2_HAZARD_RESULTS.md`](docs/D2_HAZARD_RESULTS.md), D83). The project therefore stopped growing the language and turned toward a safety policy that other code can use (D83, D95).

The first form of that is a **policy file**: plain data that names each joint's unit, limits and rate cap, the sensors each joint depends on, and the hold rule. A prototype in [`measure/policy/`](measure/policy/policy.py) turns the file into a HUN program, and HUN's unchanged engine checks every command the host sends. The prototype is not part of the `hun-interp` binary, and the product form (a CLI command or a Python package) is not decided. In this mode HUN cannot tell an AI value from a host value, so the provenance rules (S4 to S7) do not protect host code. A second benchmark, with engineers who did not build HUN as the authors, is being prepared.

**Try it:** [`docs/QUICKSTART.md`](docs/QUICKSTART.md) goes from a clone to a blocked unsafe command in under 10 minutes, from Python or C++, without learning the language.

The language, the interpreter and everything below keep working and keep their tests.

## The idea in one example

This program asks a model where the shoulder should go and moves it only if the answer passes the guard (abridged from [`examples/pick.hun`](examples/pick.hun)):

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

Wiring the model straight to the motor does not compile ([`examples/bad_direct_ai.hun`](examples/bad_direct_ai.hun)):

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

An in-range answer moves the joint. An out-of-range answer is rejected at runtime, with the reason, and the robot holds its last guarded pose:

```text
$ hun-interp examples/pick_phases.hun --rounds 1 --ai shoulder=9.9
0.75rad
6.00J
REJECT_REASON line 14: joint 'shoulder' value 9.9 out of range [-3, 3] (limits)
REJECT
rejects=1 overruns=0
```

## Why HUN exists

General-purpose languages do not check for the mistakes below, and each one can move a robot. HUN gives each a rule, enforced at compile time or checked at runtime:

| Failure in robot code | What HUN does | When |
|---|---|---|
| Adding radians to seconds, or reading degrees as radians | Units are types. `0.5rad + 2.0s` does not compile; `2.0N * 3.0m` is `6.00J`. Conversions go only through `to_rad`, `to_deg`, `to_m` and `to_mm` | Compile time |
| A NaN, infinity or out-of-range value reaching a motor | `set j = guard(x, j)` is the only way to command a motor. The guard checks finiteness, unit, limits, and the per-round rate cap. A failure is a counted reject. A second command to the same joint in one round is recorded as `MULTI_SET` (the last one wins), and is rejected when an AI value and a plain value cross. Values are never clipped | Runtime |
| Raw model output driving an actuator | AI values are `Untrusted`. They follow `propose → present → unwrap_untrusted → guard → set` and stay bound to the joint they were proposed for, including through arithmetic, functions and control flow | Compile time |
| A planner that blocks or moves motors | `think` (slow planner) may only propose and can never set a motor, directly or through a `fn`. Motors are set by the `reflex` (deadline-bound loop, no `ai()`, only bounded loops), by `main` and by the `fn`s they call | Compile time |
| A missing sensor reading treated as `0.0` | Sensors and proposals are `Value \| Missing`. A possibly-missing value can only be used inside `present(...)`, and no provider answer means `Missing`, never an invented zero | Compile time |
| Dropping the load when something goes wrong | On a reject or trap the robot holds: `hold: keep` (the default) keeps the last guarded pose. `hold: zero` is opt-in per robot | Runtime |

<p align="center">
  <img src="assets/diagrams/trust-boundary.svg" alt="The trust boundary. AI output enters through propose in think as Untrusted or Missing, is read only inside present() in reflex, unwrapped with unwrap_untrusted (bound to its joint, consumed once), and must pass guard(x, j) before set j. A failed guard is REJECT, exit 3, and HOLD applies. Any other route to set is a COMPILE_ERROR." width="100%">
</p>

## Quick start

You need [Rust](https://rustup.rs) 1.100.1 or later (`Cargo.toml` sets `rust-version`; run `rustup update` if yours is older). The crate has no dependencies.

```bash
git clone https://github.com/muf-finen/hun-lang.git
cd hun-lang
cargo build --release
```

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
| Rust library | `hun_interp::safety` is the supported API (D61): `SafetyCore::load` checks a policy file, `SafetyController::step` returns a typed `StepReport` with the verdict, the guarded commands and the reasons. Not on crates.io yet; depend on the git repo. Lower-level `run_source` and `Session` stay available |
| ROS 2 | `integrations/ros2/`: a bridge binary and a safety node that sit between an AI planner topic and a `ros2_control` command topic. Tested offline and against a stub `rclpy` in CI; not yet run on a real ROS 2 install in CI. See [its README](integrations/ros2/README.md) |
| C ABI | `include/hun.h`: `hun_run_json` returns the schema-v1 JSON (free it with `hun_free_string`). `examples/c_abi_consumer.py` calls it from Python with `ctypes`, in CI. For control loops, `examples/python/policy_demo.py` and `examples/cpp/policy_demo.cpp` use the session calls to enforce a policy file ([quickstart](docs/QUICKSTART.md)) |

### Command line

```text
hun-interp <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]...
                      [--json] [--check] [--fmt] [--compile <out.rs>]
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

## Architecture

<p align="center">
  <img src="assets/diagrams/compiler-pipeline.svg" alt="Toolchain pipeline. file.hun goes through lexer, parser, checker (units, provenance) and HIR gate (effects, AI flow). Any failure is COMPILE_ERROR, exit 2. The checked HIR runs in the interpreter (CLI, Rust library, C ABI) or is transpiled with --compile to Rust and built with rustc. Run outcomes are OK 0, REJECT 3 and TRAP 4." width="100%">
</p>

The interpreter and the `--compile` transpiler (milestone M5, slice 1) share one checked HIR. A program that fails the gate never runs on either path. The transpiler emits standalone Rust and is tested against the interpreter for byte-identical `--json` output.

<p align="center">
  <img src="assets/diagrams/reflex-think.svg" alt="Two clocks. main runs once; then each control round runs think (deadline 0.1s, may only propose) and then reflex (deadline 0.002s, sets motors through guard). Ten consecutive reflex overruns trap the program and the robot holds. Not hard real-time." width="100%">
</p>

## Evidence

Re-run the listed command before you quote any of these numbers.

| Area | Result | Reproduce |
|---|---|---|
| Test suite | 426 tests pass at v0.12.0: library (including the C ABI), binary, author guide, CLI, fault injection, M5 differential, typed safety API, cube robot demo and doctest | `cargo test` |
| Fault injection | 24 tests feed a `Session` and the C ABI sensor dropouts, NaN and infinite values, overruns, runaway loops, malformed C ABI input and forged handles. No unguarded value reached a motor. Frozen sensors and small sign flips are recorded gaps | [`docs/FAULT_INJECTION.md`](docs/FAULT_INJECTION.md) |
| ROS 2 demo, offline | 230 simulated ticks with a scripted fake AI: 34 rejected ticks, 11 with a missing sensor, 0 out-of-range commands reach the simulated arm | `python3 integrations/ros2/python/run_demo.py --check` |
| Timing | A `Session` step has a median of 27 to 44 µs for the three benchmark programs, with tails in milliseconds on a general-purpose OS. Not real-time | [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) |
| Frozen safety suites | 60 of 60 files match the expected outcome and exit code: 40 dangerous programs rejected, 20 safe programs accepted | See [Reproduce the safety suites](#reproduce-the-safety-suites) |
| Adversarial programs | 110 of 110 red-team programs in `adversarial/` get their expected outcome, each run plain and with sensor and AI inputs: 81 rejected at compile time, 6 rejected by the guard, 5 trapped (2 of them only once the sensor input reaches the division), and 18 legal programs move their motors as expected | `cargo test --test adversarial_expected` |
| Interpreter vs transpiler | Byte-identical `--json` on the 179-program corpus (examples, both safety suites, `adversarial/`), on Linux, macOS and Windows in CI | `cargo test --test m5_diff` |
| Hazard benchmark (D2) | 20 tasks, 120 programs written by AI models. The oracle counted 23 unsafe commands from HUN programs and 32 from Python + guardlib, a 28% cut, below the 50% bar set in advance. Every finding was a command sent while an input was absent; a manual review after the run found none computed from the absent value | [`docs/D2_HAZARD_RESULTS.md`](docs/D2_HAZARD_RESULTS.md) |
| Policy-file prototype (D95) | The same policy enforced by HUN's engine and by guardlib gives the same motor values and reject counts: 22 policies, 4,400 random multi-round cases, 0 differences | `python3 measure/policy/parity_policy.py --lib target/release/libhun_interp.so --cases 200 --seed 1` after `cargo build --release` |
| Differential fuzz | Generated programs with user functions, nested `return`/`break` and AI values in conditions, compared between interpreter and compiled binary. 150 cases on every PR. Its first runs found the bugs fixed as D55 and D57 | `scripts/diff_fuzz.py` |
| Fuzz and property smoke | 300 seeded fuzz cases end in controlled outcomes; 200 property cases, 0 failures | `scripts/fuzz-smoke.py`, `scripts/property_smoke.py` |
| AI-authoring exam (M3) | On unseen problems, HUN 20/20 and Python 20/20 on each of sets 4, 7, 8 and 9. Equal scores, so this does not show that HUN is better than Python | `DECISIONS.md` D30 to D35. Raw results stay on the owner's machine |
| MuJoCo pick demo | A planar arm picks a cube with a friction grasp; every waypoint goes through the guard | `demo/mujoco_pick2.py` |

<p align="center">
  <img src="demo/pick2_sheet.png" alt="MuJoCo pick demo storyboard: the arm descends under guard, pinches the cube and lifts it." width="100%">
</p>

The demo is a simulation. The friction grasp is sensitive to its parameters (see [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md)), and simulation results are not evidence of safety on physical hardware.

**Grasp modes (weld vs friction).** The demo default is `GRASP=friction`: the cube is carried by finger contact friction only, and CI requires a positive measured lift. `GRASP=weld` is an alternative that, after the pinch, switches on a rigid MuJoCo `connect` constraint between the fingertip and the cube. It holds the cube by construction, so a lift in weld mode does not show that the grasp works. Compare the two with `GRASP=weld` and `GRASP=friction` (the interpreter and the guard path are the same in both). The history of the friction tuning is in the docstring of `demo/mujoco_pick2.py`.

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

## Status

| | |
|---|---|
| **Implemented and tested** | Lexer, parser, unit and provenance checker, HIR effect gate, interpreter. CLI with `--json`, `--check`, `--fmt` and `--compile`. Typed Rust safety API and stateful `Session`. C ABI. `AiProvider` seam for a host-supplied model. Release binaries for Windows, Linux and macOS (x86-64) |
| **Experimental** | ROS 2 bridge and safety node (offline and stub-tested only). `.hun → Rust` transpiler (M5 slice 1). Policy-file prototype in `measure/policy/` (D95; Python, not part of the binary). macOS arm64 builds are tested weekly but not released |
| **Known gaps** | Index syntax `name[i]` is rejected by the lexer. An AI value can still influence another joint through timing (`overruns()`) and through `present(<joint>)`, which changes at most once per run (D53, D89). Deadlines are measured on the wall clock. `ratelimits` caps travel per control round, not per second, so the host's loop rate sets the real speed unless the robot declares `min_period:` (D67), which lets a `Session` reject steps that come too fast. A `Session` does nothing when the host stops stepping, so keep a command timeout in the driver. In-process host code is trusted: HUN is not a sandbox. Full list: [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md) |
| **Not available** | Native machine code, calling C libraries from HUN, multi-robot programs, a bundled AI model or API key, perception, memory and planning layers, hard real-time guarantees, any hardware support |

## Roadmap

[`ROADMAP.md`](ROADMAP.md) is the single source for work order and exit criteria. Since 2026-12-18 the work order is integration first: growing the language is paused while HUN is made usable and measurable as a safety layer in existing robot stacks. Since 2026-12-20 that work goes into the policy-file form (D83, D95). The milestones below track the language; M6 has no code and stays paused.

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

## Documentation

| Document | What it covers |
|---|---|
| [Website](https://muf-finen.github.io/hun-lang/) | Overview, examples and evidence |
| [`docs/QUICKSTART.md`](docs/QUICKSTART.md) | Block an unsafe AI command with a policy file, from Python or C++, in under 10 minutes |
| [`SPEC.md`](SPEC.md) | The normative language specification |
| [`AUTHOR_GUIDE.md`](AUTHOR_GUIDE.md) | How to write correct HUN. Every fenced example is run by `tests/author_guide_examples.rs` |
| [`SAFETY_CONTRACT.md`](SAFETY_CONTRACT.md) | Each guaranteed property with its test, and what is explicitly not guaranteed |
| [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md) | Confirmed open gaps |
| [`DECISIONS.md`](DECISIONS.md) | Every design decision and the reason for it |
| [`CHANGELOG.md`](CHANGELOG.md) | Release history |
| [`docs/D2_HAZARD_RESULTS.md`](docs/D2_HAZARD_RESULTS.md) | The hazard benchmark against Python + guardlib, and why the project changed direction |
| [`docs/GUARD_COMPARISON.md`](docs/GUARD_COMPARISON.md) | HUN against hand-written Rust and Python guards: correctness, speed, memory and code size |
| [`docs/FAULT_INJECTION.md`](docs/FAULT_INJECTION.md) and [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) | Fault campaigns, and timing of a `Session` step |
| [`integrations/ros2/README.md`](integrations/ros2/README.md) | The ROS 2 bridge, safety node and audit log |
| [`docs/RELEASING.md`](docs/RELEASING.md) | How a release is gated and published |

## Contributing

Read [`CONTRIBUTING.md`](CONTRIBUTING.md) first. The rules that matter most:

- Never edit tests, expected outputs or gate files to make a check pass.
- Write the failing test first, and record language changes in `DECISIONS.md`.
- State a number only with the command that produced it.

The gate must pass before every commit: `bash scripts/gate.sh` on Linux, or the Windows commands in [Reproduce the safety suites](#reproduce-the-safety-suites).

## Security

Report a safety or security bug privately as described in [`SECURITY.md`](SECURITY.md).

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
