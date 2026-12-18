<p align="center">
  <img src="assets/banners/hero.svg" alt="HUN — a safety-first programming language for robot/AI control" width="860">
</p>

<h1 align="center">
  <img src="assets/logo/hun-logo.svg" alt="" width="40" align="center">&nbsp;HUN
</h1>

<p align="center">
  <b>A safety-first programming language for robots driven by AI.</b><br>
  Units are types. Every motor command passes <code>guard()</code>. AI output is <code>Untrusted</code> until proven otherwise.
</p>

<p align="center">
  <a href="https://github.com/muf-finen/hun-lang/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/muf-finen/hun-lang/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/muf-finen/hun-lang/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/muf-finen/hun-lang.svg"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue.svg"></a>
  <img alt="Rust: std only" src="https://img.shields.io/badge/rust-std%20only%2C%20no%20LLVM-orange.svg">
  <img alt="Status: alpha, simulation only" src="https://img.shields.io/badge/status-alpha%20%C2%B7%20simulation%20only-lightgrey.svg">
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#the-language-in-one-minute">Language</a> ·
  <a href="#safety-model">Safety model</a> ·
  <a href="#evidence">Evidence</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#documentation">Docs</a> ·
  <a href="ROADMAP.md">Roadmap</a>
</p>

> **Status: alpha (0.x), simulation only.** HUN is an interpreter, a
> `.hun → Rust` transpiler, a Rust library and a C ABI. It is **not** hard
> real-time and **not** hardware safety: it does not replace an e-stop,
> driver torque limits or a watchdog. Every property claimed below has a
> named test; see [`SAFETY_CONTRACT.md`](SAFETY_CONTRACT.md) for what is and
> is not guaranteed.

*The name: หุ่น (hùn) means "robot" or "puppet" in Thai.*

---

## Why HUN

Robot programs fail in ways general-purpose languages have no words for:
adding radians to seconds, letting a NaN slip through a range check,
dropping a held load when something goes wrong, or letting a language
model's output drive a motor directly. HUN turns those mistakes into
compile errors or counted, explained runtime rejects.

| Hazard | What HUN does |
|---|---|
| Unit confusion | Units are types: `0.5rad + 2.0s` does not compile, `2.0N * 3.0m` is `6.00J`. |
| Unchecked motor commands | The only way to move a joint is `set j = guard(x, j)`: finite, unit, limits and rate limit are checked, otherwise the command is rejected with a reason. |
| AI output reaching a motor | `ai()` returns `Untrusted`. It must flow `propose → present → unwrap_untrusted → guard → set`, stays bound to the joint it was proposed for, and is consumed once. No provider value means **Missing**, never an invented `0.0`. |
| Slow planning blocking fast control | Two clocks: `reflex` (deadline-bound control loop) and `think` (slow planner). `think` can never set a motor. |
| Unsafe stops | On reject or trap the robot **holds** its last guarded pose (`hold: keep`, the default) instead of cutting torque. `hold: zero` is opt-in. |
| Missing sensors | Sensors and proposals are `Value` or `Missing`; using one outside `present(...)` is a compile error. |

HUN is built from scratch in Rust with **no dependencies** (std only, no LLVM).

## Quick start

**Requirements:** Rust **1.100.1 or newer** (the `rust-version` in
[`Cargo.toml`](Cargo.toml)). Install it with [rustup](https://rustup.rs).

```bash
git clone https://github.com/muf-finen/hun-lang.git
cd hun-lang
cargo build --release
```

Run the examples:

```console
$ ./target/release/hun-interp examples/hello.hun
6.00J
2.00m/s
OK
rejects=0 overruns=0

$ ./target/release/hun-interp examples/pick.hun --rounds 1 --ai shoulder=0.5
shoulder=0.5rad
OK
rejects=0 overruns=0

$ ./target/release/hun-interp examples/pick_phases.hun --rounds 1 --ai shoulder=9.9
0.75rad
6.00J
REJECT_REASON line 14: joint 'shoulder' value 9.9 out of range [-3, 3] (limits)
REJECT
rejects=1 overruns=0
$ echo $?
3
```

The last run shows the guard at work: the AI proposed `9.9rad` for a joint
limited to ±3 rad, so the command is rejected with a reason, the robot holds
its pose, and the exit code is `3`.

### Prebuilt binaries

Each [release](https://github.com/muf-finen/hun-lang/releases/latest) ships
Windows, Linux and macOS (x86-64) binaries with a `.sha256` file next to each.
Assets are built only after the release gate passes. Verify a download with:

```bash
sha256sum -c hun-interp-linux-x86_64.sha256
```

### Install scripts

No admin rights, no PATH or registry changes; each script smoke-tests the
installed binary.

| Platform | Command | Installs to |
|---|---|---|
| Windows, build and run all examples | `powershell -ExecutionPolicy Bypass -File scripts\quickstart.ps1` | (runs in place) |
| Windows | `powershell -ExecutionPolicy Bypass -File scripts\install-windows.ps1` | `%LOCALAPPDATA%\Programs\HUN` |
| Linux / macOS | `bash scripts/install-unix.sh` | `~/.local/share/hun` |

## The language in one minute

[`examples/hello.hun`](examples/hello.hun): a robot with one joint, units as types.

```hun
hun 0
robot arm1 {
  joints: shoulder: rad
  limits: shoulder: -3.0rad..3.0rad
  reflex control() -> rad {
    deadline 0.002s
    return 0.0rad
  }
  think plan() -> dimensionless {
    deadline 0.1s
    return 0.0
  }
  main {
    set shoulder = guard(0.5rad, shoulder)
    print(2.0N * 3.0m)
    print(1.0m / 0.5s)
  }
}
```

### Allowed: AI proposes, the reflex loop decides

From [`examples/pick.hun`](examples/pick.hun) (abridged). The slow `think`
loop asks the model for a target; the fast `reflex` loop only uses it if it
is present, and only through `guard()` for the same joint.

```hun
think plan() -> dimensionless {
  deadline 0.1s
  propose shoulder = ai("pick the box")
  return 0.0
}

reflex control() -> rad {
  deadline 0.002s
  if present(proposal_shoulder) {
    set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)
  }
  return 0.0rad
}
```

### Rejected: AI straight to a motor

[`examples/bad_direct_ai.hun`](examples/bad_direct_ai.hun) never runs. The
program fails the HIR gate before execution:

```hun
main {
  set shoulder = ai("pick the box")
}
```

```console
$ ./target/release/hun-interp examples/bad_direct_ai.hun
COMPILE_ERROR
HIR effect check: line 15: set needs Guarded<T> from guard(..., shoulder), got Unknown [hint: route the value through guard(...): set <joint> = guard(<value>, <joint>)]
```

Provenance is part of the type: a value unwrapped from a `shoulder`
proposal cannot be guarded for `elbow`, and a wrong-unit `guard` is a
compile error too ([SPEC §6](SPEC.md)).

The [Author guide](AUTHOR_GUIDE.md) covers the rest of the language; every
fenced example in it is run by `tests/author_guide_examples.rs`.

## Command line

```text
hun-interp <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]...
                      [--json] [--check] [--fmt] [--compile OUT.rs]
hun-interp --help | --version
```

| Flag | Effect |
|---|---|
| `--rounds N` | Reflex/think rounds after `main` (default 1) |
| `--sensor K=V` | Sensor reading for this run (repeatable; `V` may be `nan`/`inf`) |
| `--ai JOINT=V` | Untrusted AI proposal for `JOINT` (repeatable) |
| `--json` | One schema-v1 JSON object on stdout; exit codes unchanged |
| `--check` | Parse and run the HIR gate only; never executes |
| `--fmt` | Print the program in canonical form; never executes |
| `--compile OUT.rs` | Transpile to standalone Rust (std only) |

**Exit codes:** `0` ok · `2` compile error · `3` reject · `4` trap · `64` usage error · `66` cannot read file.

`--json` output (schema v1) for the `pick.hun` run above:

```json
{"schema":1,"outcome":"ok","lines":[],"motors":{"shoulder":"0.50rad"},"motors_exact":{"shoulder":"0.5rad"},"reject_reasons":[],"rejects":0,"overruns":0,"trap":null,"hold":["HOLD(keep) (missing sensor)"],"error":null}
```

A transpiled program builds with plain `rustc` and takes the same arguments
as the interpreter, program path first:

```bash
./target/release/hun-interp examples/pick.hun --compile pick.rs
rustc -O -o pick pick.rs
./pick examples/pick.hun --rounds 1 --ai shoulder=0.5
```

## Embedding

- **Rust:** the crate is also a library. `hun_interp::run_source(src, rounds, &ai, &sensors)`
  returns a structured `Outcome` identical to the `--json` schema v1;
  `run_source_with_provider` lets a host plug in its own `ai()` answerer
  through the `AiProvider` trait. Answers still enter only as `Untrusted`
  proposals.
- **C, Python and other hosts:** the crate builds a `cdylib` with a stable
  C ABI in [`include/hun.h`](include/hun.h): stateless `hun_run_json`, plus a
  stateful `hun_session_open/step/close` API that keeps rate-limit anchors and
  hold state across steps. [`examples/c_abi_consumer.py`](examples/c_abi_consumer.py)
  (ctypes) runs in CI.

No model, API key or network code lives in this repository; a real model
backend is host code.

## Safety model

These are the project invariants (from [`AGENTS.md`](AGENTS.md)). A change
that weakens one is rejected.

1. The only path to a motor is `set j = guard(x, j)`: finite, unit, limits, rate limit. No host or C ABI function goes around it.
2. A guarded value drives only the joint it was guarded for.
3. AI output is `Untrusted` and stays bound to the joint it was proposed for.
4. `think` never sets a motor, directly or through any chain of user functions.
5. A variable keeps its type and unit for life.
6. A possibly-Missing value is used only under `present()`.
7. Anything unclear fails closed: compile error, reject or trap.
8. Programs that are valid today keep working; breaking one needs a new SPEC version and a recorded decision.

[`SAFETY_CONTRACT.md`](SAFETY_CONTRACT.md) maps each guaranteed property to
the tests that prove it, and lists what is explicitly **not** guaranteed:
the first command of a never-commanded joint is not rate-limited, in-process
host code is trusted, there is no hard real-time, and more.

## Evidence

Measured, not claimed. Each number comes from the command next to it;
re-run before quoting one.

| Area | Result | Reproduce |
|---|---|---|
| Unit and integration tests | 97 passing at `231f961`: 80 library (incl. C ABI) + 1 binary + 1 author-guide + 8 CLI numeric + 7 M5 differential | `cargo test` |
| Safety suites | 60/60 files match expected outcome and exit code: 40/40 dangerous programs rejected, 20/20 safe programs accepted | `scripts\gate.cmd`, or `python3 scripts/gate_suites.py target/release/hun-interp` |
| Transpiler (M5 slice 1) | Byte-identical `--json` to the interpreter on all 177 corpus programs; CI runs the differential on Windows, Linux and macOS | `cargo test --test m5_diff` |
| Fuzz and property smokes | 300 seeded fuzz cases, all controlled exit codes; 200 property cases, 0 failures | `scripts/fuzz-smoke.py`, `scripts/property_smoke.py` |
| AI-authoring exam (M3) | HUN 20/20 = Python 20/20 on unseen problems with a locked SPEC. This is a tie, not evidence that HUN is better | [`DECISIONS.md`](DECISIONS.md) D30–D33, D35 |
| MuJoCo pick demo | Planar pick with a friction grasp; every waypoint passes the guard. Runs headless in CI | `demo/mujoco_pick2.py` |

<p align="center">
  <img src="demo/pick2_sheet.png" alt="MuJoCo pick demo: the arm descends under guard, pinches and lifts the cube" width="720">
</p>

## Architecture

<p align="center">
  <img src="assets/diagrams/compiler-pipeline.svg" alt="Compiler pipeline: source .hun → lexer → parser → checker → HIR gate → interpreter → outcome" width="760">
</p>

A program goes `lexer → parser → checker (units, provenance) → HIR gate
(effects) → interpreter`. A program that fails the HIR gate never executes.
The same gated HIR feeds the transpiler.

<p align="center">
  <img src="assets/diagrams/safety-pipeline.svg" alt="AI safety pipeline: think ai() → propose → reflex proposal → present → unwrap → guard → set" width="760">
</p>

<p align="center">
  <img src="assets/diagrams/reflex-think.svg" alt="Two clocks: reflex (fast, deadline-bound) and think (slow planner), separated by construction" width="760">
</p>

### Repository layout

| Path | Contents |
|---|---|
| `src/lexer.rs`, `src/parser.rs` | Tokens and grammar (SPEC §2, §5, §6, §8) |
| `src/checker.rs` | Unit and provenance checker plus the interpreter |
| `src/hir.rs` | Typed HIR and the effect gate every program must pass |
| `src/codegen.rs` | M5 `.hun → Rust` transpiler |
| `src/lib.rs`, `src/ffi.rs`, `include/hun.h` | Rust library API and C ABI |
| `src/main.rs` | `hun-interp` command line |
| `examples/` | Runnable programs and host examples (JSON, C ABI) |
| `safety-tests/`, `safety-tests-v2/` | Frozen dangerous/safe suites with expected outcomes |
| `adversarial/` | Red-team probes |
| `tests/` | Author-guide, CLI and transpiler differential tests |
| `demo/` | MuJoCo simulation demos |
| `scripts/` | Gate, install, fuzz and property scripts |
| `docs/` | Docs site source and design documents |

## Project status

| Milestone | Status |
|---|---|
| M1 Language foundation | Done at interpreter level |
| M2 Safety and effect system | Done at interpreter level |
| M3 AI-native language | Passed (exam set 4: tie with Python on unseen problems) |
| M4 Learning and evolution | First cycle measured |
| M5 Native compiler | Slice 1 done (`.hun → Rust`, no LLVM) |
| M6 AI brain (perception, memory, planning) | Measurement criteria approved; not complete |
| M7 Robotics simulation | MuJoCo pick demo |
| M8–M9 Advanced robotics, self-evolving ecosystem | Not started |

Not yet available: native machine code, calling C libraries from HUN,
index syntax `name[i]`, hard real-time guarantees. See
[`ROADMAP.md`](ROADMAP.md) for exit criteria and [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md)
for open gaps.

## Documentation

| Document | What it is |
|---|---|
| [Docs site](https://muf-finen.github.io/hun-lang/) | Overview site (source: `docs/index.html`) |
| [`SPEC.md`](SPEC.md) | The normative language specification |
| [`AUTHOR_GUIDE.md`](AUTHOR_GUIDE.md) | How to write correct HUN programs |
| [`SAFETY_CONTRACT.md`](SAFETY_CONTRACT.md) | Guaranteed and non-guaranteed properties, each with its test |
| [`DECISIONS.md`](DECISIONS.md) | Every design decision and its reason |
| [`ROADMAP.md`](ROADMAP.md) | Milestones M1–M9 and their exit criteria |
| [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md) | Confirmed open gaps |
| [`CHANGELOG.md`](CHANGELOG.md) | Release history |
| [`docs/RELEASING.md`](docs/RELEASING.md) | How releases are gated and published |

Some design documents are written in Thai.

## Contributing

Failing cases, new examples and spec clarifications are the most useful
contributions right now. Read [`CONTRIBUTING.md`](CONTRIBUTING.md) first. In
short: never edit tests or expected outputs to make the checker pass, record
spec changes in `DECISIONS.md`, and back every claim with a command and its
output.

Please follow the [Code of Conduct](CODE_OF_CONDUCT.md). If you find a way
for an unguarded value to reach a motor, report it privately as described in
[`SECURITY.md`](SECURITY.md) rather than in a public issue.

## License

[MIT](LICENSE)
