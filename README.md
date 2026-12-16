<p align="center">
  <img src="assets/banners/hero.svg" alt="HUN — a safety-first programming language for robot/AI control" width="860">
</p>

<p align="center">
  <img src="assets/logo/hun-logo.svg" alt="HUN logo" width="72">
</p>

<h1 align="center">HUN</h1>

<p align="center"><i>Hungarian? No. หุ่น = "robot" in Thai.</i></p>

<p align="center">
  A safety-first programming language for robot/AI control, built from scratch:
  its own lexer, parser, unit/safety checker and interpreter in Rust (std only, no LLVM).
</p>

<p align="center">
  <a href="https://github.com/muf-finen/hun-lang/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/muf-finen/hun-lang/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/muf-finen/hun-lang/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/muf-finen/hun-lang.svg"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-yellow.svg"></a>
  <a href="https://muf-finen.github.io/hun-lang/"><img alt="Docs" src="https://img.shields.io/badge/docs-muf--finen.github.io-blue"></a>
</p>

<p align="center">
  <b>Status:</b> alpha (0.x, simulation only) ·
  <b>Latest release:</b> <a href="https://github.com/muf-finen/hun-lang/releases/latest">releases/latest</a> ·
  <b>Docs:</b> https://muf-finen.github.io/hun-lang/ ·
  <b>Spec:</b> <a href="SPEC.md">SPEC.md</a> ·
  <b>Author guide:</b> <a href="AUTHOR_GUIDE.md">AUTHOR_GUIDE.md</a>
</p>

---

## Why HUN exists

Robot programs fail in ways general-purpose languages don't even name:
adding radians to seconds, dividing by a sensor period of zero, letting a
NaN sail through a safety check, or letting raw AI output drive a motor.
HUN makes those mistakes unrepresentable or loudly rejected:

- **Units are types** — `0.5rad + 2.0s` is a compile error; `N × m = J` is fine.
- **The only path to a motor is `guard()`** — every value (human-written or
  AI-proposed) must pass finite + range + unit checks before `set`.
- **AI output is `Untrusted<T>`** — it cannot reach a motor directly, ever.
  It flows `propose → present → unwrap_untrusted → guard → set`, and a proposal
  with no provider value is **Missing**, never an invented `0.0`.
- **Two clocks** — `reflex` (deadline-bound fast loop) and `think` (slow
  planner) cannot write each other's state.
- **Stop means HOLD, not drop** — on trap/reject the robot *keeps its last
  guarded pose* (`hold: keep`, the default) instead of cutting torque and
  dropping the load. `hold: zero` is opt-in per robot.
- **Missing sensor ≠ crash** — sensors and proposals are `Value | Missing`;
  using a possibly-missing value without `present()` is a compile error.
- **Observable guard** — `guarded_ok(joint)` (read-only) tells a program whether
  its last `guard` for that joint approved or rejected.

Measured, not claimed: see *Evidence* below. We do not claim HUN is "better"
than Python/Rust without numbers — the numbers are in the repo.

## Architecture

![Compiler pipeline: source .hun → lexer → parser → checker → HIR gate → interpreter → outcome](assets/diagrams/compiler-pipeline.svg)

![AI safety pipeline: think ai() → propose → reflex proposal → present → unwrap → guard → set](assets/diagrams/safety-pipeline.svg)

![Two clocks: reflex (fast, deadline-bound) and think (slow planner), separated by construction](assets/diagrams/reflex-think.svg)

The interpreter path is `lexer → parser → checker (units/provenance) → HIR gate
(effect check) → interpreter`. A program that fails the HIR gate never executes.
The same gated HIR feeds the M5 slice-1 transpiler (`--compile`), which emits
standalone Rust with no LLVM — see *Current implementation status*.

## Language examples

`examples/hello.hun` — units as types (`N × m = J`, `m / s`):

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

### Safe vs unsafe

This is allowed — the proposal is unwrapped inside its `present()` branch,
then guarded for its own joint (`examples/pick.hun`, abridged):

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

This is rejected at compile time — no `guard()`, no path to the motor
(`examples/bad_direct_ai.hun`):

```hun
main {
  set shoulder = ai("pick the box")   // COMPILE_ERROR
}
```

```text
$ hun-interp examples/bad_direct_ai.hun
COMPILE_ERROR
HIR effect check: line 15: set needs Guarded<T> from guard(..., shoulder), got Unknown [hint: route the value through guard(...): set <joint> = guard(<value>, <joint>)]
```

Same for cross-joint laundering: a value unwrapped from a `shoulder` proposal
cannot `guard(..., elbow)` — provenance is part of the type, and both a
wrong-joint and a wrong-unit `guard` are compile errors (SPEC §6).

## Installation

Prerequisites: [Rust](https://rustup.rs) (stable), `cargo build`.
The crate has **no dependencies** — std only, no LLVM (`Cargo.toml`).

**Prebuilt binaries** (Windows/Linux/macOS x86-64) are published on
[Releases](https://github.com/muf-finen/hun-lang/releases) with bare-name
`.sha256` files, only after the release gate passes on Linux.

**Windows one-command quickstart** (builds + runs all verified examples,
does not install Rust or modify PATH):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\quickstart.ps1
```

Prefer an installed binary? `scripts\install-windows.ps1` copies the
release build (plus examples) into `%LOCALAPPDATA%\Programs\HUN` —
no admin, no PATH/registry changes, smoke-tested on install.
Linux/macOS equivalent: `bash scripts/install-unix.sh` (default
`~/.local/share/hun`, same no-sudo/no-PATH guarantees).

Embedding HUN in Rust? The crate also builds as a library
(`src/lib.rs`): `hun_interp::run_source(src, rounds, &ai, &sensors)`
returns a structured `Outcome` (outcome/lines/motors/rejects/trap/hold)
identical to `--json` schema v1 — the CLI is a thin wrapper over it.

From C/Python/other hosts: the same crate builds a cdylib with a
stable C ABI (`include/hun.h`): `hun_run_json(source, rounds, ai_kv,
sensor_kv)` returns the schema-v1 JSON string (free with
`hun_free_string`), plus `hun_exit_code_for_outcome`. Verified by
`examples/c_abi_consumer.py` (ctypes) in CI.

## Quick start

```bash
cargo build
./target/debug/hun-interp examples/hello.hun
# 6.00J          <- N x m = J (units are types)
# 2.00m/s        <- m / s
# OK
./target/debug/hun-interp examples/pick.hun --rounds 1 --ai shoulder=0.5
# shoulder=0.50rad
# OK
./target/debug/hun-interp examples/pick_phases.hun --rounds 2 \
  --ai shoulder=0.61 --ai elbow=2.35 --ai grip=0.02
# 0.75rad / 6.00J / OK   (proposals pass guard every phase)
./target/debug/hun-interp examples/pick_phases.hun --rounds 1 --ai shoulder=9.9
# REJECT                  (out-of-range proposal rejected, robot holds pose)
./target/debug/hun-interp examples/bad_direct_ai.hun
# COMPILE_ERROR (ai() outside propose in think — see SPEC §6)
```

Expected output for `examples/pick.hun`:

```text
shoulder=0.50rad
OK
```

CLI surface (`hun-interp --help`):

```text
hun <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]... [--json] [--check] [--fmt] [--compile <out.rs>]
hun --help | --version
```

Exit codes: `0` ok · `2` compile_error · `3` reject · `4` trap · `64` usage ·
`66` cannot read file. `--json` emits one schema-v1 object on stdout;
`--check` validates without executing; `--fmt` reprints canonically.

## Evidence

![HUN MuJoCo pick demo: arm descends under guard, pinches, and lifts the cube](demo/pick2_sheet.png)

| Area | Result | Reproduce |
|---|---|---|
| Safety suites | 60/60 files match expected (outcome kind + exit code): 40/40 dangerous rejected, 20/20 safe accepted | `scripts\gate.cmd` |
| Tests | 92 tests green at `63907a6` (75 lib incl. C ABI + 1 bin + 1 CLI-numeric + 8 author-guide + 7 M5 differential); re-run before quoting a number | `cargo test` (see `scripts\gate.cmd`) |
| M5 slice 1 (`.hun -> Rust`, no LLVM) | `hun-interp <file.hun> --compile <out.rs>` then `rustc -O`: byte-identical `--json` to the interpreter on all 177 corpus programs (examples + both safety suites + adversarial/); multi-reflex mirrors first-only; CI arg forms (`--rounds/--ai/--sensor`), default text mode, and full CLI surfaces (`--help/--version/--check/--fmt`, exit 64/66) differential-tested (motor listing in joint declaration order on both sides, D35.7) | `tests/m5_diff.rs`, `DECISIONS.md` D34 |
| Fuzz / property smokes | 300 seeded fuzz cases all controlled outcomes; 200 property cases, 0 failures | `scripts/fuzz-smoke.py`, `scripts/property_smoke.py` |
| AI-authoring exam (M3) | Sets 4/7/8/9 each: HUN 20/20 = Python 20/20 on unseen problems, strict criterion — a tie, not evidence of being better | `DECISIONS.md` D30–D33, D35; raw results on the owner machine (`_internal/exam/`, not in this repo) |
| MuJoCo pick demo | planar pick with friction grasp, every waypoint through the guard | `demo/mujoco_pick2.py` |

Honest limits: interpreter and simulation evidence only. It is **not** hard
real-time and **not** hardware safety. A host can plug a real `ai()` answerer
via the `AiProvider` trait (D25) — it still enters only as an `Untrusted`
proposal; no model/key is in this repo (host code). `hold: zero` zeroes the
rejected joint on reject and all joints on trap (see `KNOWN_ISSUES.md`).
HUN does not replace an independent e-stop, driver torque limits or a
watchdog. See `SECURITY.md` to report a safety bug.

The M3 exam results are stated exactly as measured: เสมอ Python บนโจทย์ที่ AI สร้างในขอบเขตภาษา ไม่ใช่หลักฐานว่า
ดีกว่า (ties Python on AI-authored problems within the language
scope — not evidence of being better).

## Current implementation status

- **Interpreter (alpha, 0.x):** lexer, parser, checker, HIR gate, interpreter,
  Rust library + C ABI (`include/hun.h`), CLI with `--json/--check/--fmt/--compile`.
- **M5 slice 1 (transpiler):** `.hun →` standalone Rust, no LLVM, proven
  byte-identical to the interpreter on 177 programs (`tests/m5_diff.rs`,
  `DECISIONS.md` D34). Multi-reflex programs mirror the interpreter's
  first-reflex-only runtime (documented divergence, not a silent one).
- **Not yet:** native machine code, HUN calling C libraries, perception /
  memory / planning layers, hard real-time guarantees (SPEC §12,
  `KNOWN_ISSUES.md`).

## Roadmap

See [`ROADMAP.md`](ROADMAP.md) for the authoritative milestone table
(M1–M9). In short:

1. **Real AI provider path** — a live model feeding `propose` through the
   same `Untrusted → present → unwrap → guard` chain (keys never in-repo).
   The host seam (`AiProvider`, D25) exists; a concrete model backend is
   host code outside this repo.
2. **Perception / memory / planning** layers above the reflex/think split.
3. **Codegen beyond slice 1** — further slices only after an ADR in
   `DECISIONS.md` and owner approval; semantics must match the interpreter
   (differential tests).
4. **C interop** through the same guard path; more physics units and joint
   types without breaking v0 programs.

## Project gate

Releases are gated by `scripts/gate.cmd` (owner-confirmed release condition):

```bat
scripts\gate.cmd
```

It pins `CARGO_HOME`/`RUSTUP_HOME` to the project-local `.cargo`/`.rustup`,
then exits 0 only if `cargo test` passes **and** both safety suites match
`expected/*.json` on outcome kind + exit code (60/60). The gate runs on the
exact commit to be tagged, before tagging, and its result is recorded in the
release notes. The same checks run in CI on every push.

## Documentation

- **Docs site:** https://muf-finen.github.io/hun-lang/ (source: `docs/index.html`)
- **Spec:** [`SPEC.md`](SPEC.md) — the single normative specification
- **Author guide:** [`AUTHOR_GUIDE.md`](AUTHOR_GUIDE.md) — how to write correct HUN programs (every fenced example is machine-run by `tests/author_guide_examples.rs`)
- **Decisions:** [`DECISIONS.md`](DECISIONS.md) — every design decision with its reason
- **Changelog:** [`CHANGELOG.md`](CHANGELOG.md)
- **Known issues:** [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md)
- **Roadmap:** [`ROADMAP.md`](ROADMAP.md) · **Security:** [`SECURITY.md`](SECURITY.md)

## Contributing

See [`CONTRIBUTING.md`](CONTRIBUTING.md). The short version: never edit
tests/expected outputs to make the checker pass, record spec changes in
`DECISIONS.md`, and measure — don't claim.

## License

MIT — see [LICENSE](LICENSE).
