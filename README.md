# HUN — a programming language for robot/AI brains

> *Hungarian? No. หุ่น = "robot" in Thai.* A new, safety-first language for
> robot control, built from scratch: its own lexer, parser, type/unit checker
> and interpreter in Rust (std only, no LLVM).

![CI](https://github.com/muf-finen/hun-lang/actions/workflows/ci.yml/badge.svg)
[![Latest release](https://img.shields.io/github/v/release/muf-finen/hun-lang.svg)](https://github.com/muf-finen/hun-lang/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Docs](https://img.shields.io/badge/docs-muf--finen.github.io-blue)](https://muf-finen.github.io/hun-lang/)

**Latest release:** [`v0.3.7`](https://github.com/muf-finen/hun-lang/releases/tag/v0.3.7) · **Docs:** https://muf-finen.github.io/hun-lang/ · **Spec:** [`SPEC.md`](SPEC.md)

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

## Try it (Windows, x86-64)

Prerequisites: [Rust](https://rustup.rs) (stable), `cargo build`.

Windows one-command quickstart (builds + runs all verified examples,
does not install Rust or modify PATH):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\quickstart.ps1
```

Prefer a installed binary? `scripts\install-windows.ps1` copies the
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

```
shoulder=0.50rad
OK
```

A program that tries to drive a motor straight from AI output:

```hun
hun 0
robot arm1 {
  joints: shoulder: rad
  limits: shoulder: -3.0rad..3.0rad
  reflex control() -> rad { deadline 0.002s
    return 0.0rad }
  think plan() -> dimensionless { deadline 0.1s
    return 0.0 }
  main {
    set shoulder = ai("pick the box")   // COMPILE_ERROR: no guard
  }
}
```

```bash
$ hun bad.hun
COMPILE_ERROR
line 15: `ai(...)` allowed only as `propose <joint> = ai(...)` in think (SPEC §6)
```

## Measured state (v0.4.4)

![HUN MuJoCo pick demo: arm descends under guard, pinches, and lifts the cube](demo/pick2_sheet.png)

| Area | Result | Reproduce |
|---|---|---|
| Safety suites | 40/40 dangerous rejected, 20/20 safe accepted (outcome kind + exit code) | `scripts/gate.cmd` |
| Tests | 68 tests (54 lib + 1 bin + 8 integration + 5 M5 differential), debug and release | `cargo test && cargo test --release` |
| M5 slice 1 (`.hun -> Rust`, no LLVM) | `hun-interp <file.hun> --compile <out.rs>` then `rustc -O`: byte-identical `--json` to the interpreter on all 177 corpus programs (examples + both safety suites + adversarial/); multi-reflex mirrors first-only; CI arg forms (`--rounds/--ai/--sensor`), default text mode, and full CLI surfaces (`--help/--version/--check/--fmt`, exit 64/66) differential-tested (motor-listing order differs by design: HashMap vs declaration order) | `tests/m5_diff.rs`, `DECISIONS.md` D34 |
| AI-authoring exam (M3, sets 7–9) | HUN 20/20 = Python 20/20 on unseen problems, strict criterion, 3 sets in a row | `DECISIONS.md` D30–D33; raw results in `_internal/exam/set7..set9` (owner machine) |
| MuJoCo pick demo | planar pick with friction grasp, every waypoint through the guard | `demo/mujoco_pick2.py` |

Honest limits: interpreter and simulation evidence only. It is **not** hard
real-time and **not** hardware safety. A host can plug a real `ai()` answerer
via the `AiProvider` trait (D25) — it still enters only as an `Untrusted`
proposal; no model/key is in this repo (host code). `hold: zero` zeroes the
rejected joint on reject and all joints on trap (see `KNOWN_ISSUES.md`).
HUN does not replace an independent e-stop, driver torque limits or a
watchdog. See `SECURITY.md` to report a safety bug.

The M3 exam result (sets 7–9, `DECISIONS.md` D33) is stated exactly as
measured: เสมอ Python 20/20 บนโจทย์ที่ AI สร้างในขอบเขตภาษา ไม่ใช่หลักฐานว่า
ดีกว่า (ties Python 20/20 on AI-authored problems within the language
scope — not evidence of being better).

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

## Documentation & deployment

- **Docs site:** https://muf-finen.github.io/hun-lang/ (source: `docs/index.html`)
- **Releases:** push a `v*` tag (or run *Release* workflow manually) →
  multi-platform binaries (Windows/Linux/macOS x86-64) with bare-name
  `.sha256` files, verified by downloading the real assets after each release.
- **CI gates:** `.github/workflows/ci.yml` on every push/PR.

## Roadmap (contributions welcome)

1. **Real AI provider path** — a live model feeding `propose` through the
   same `Untrusted → present → unwrap → guard` chain (keys never in-repo).
   The host seam (`AiProvider`, D25) exists; a concrete model backend is
   host code outside this repo.
2. **Perception / memory / planning** layers above the reflex/think split.
3. **Codegen without LLVM** — only after an ADR in `DECISIONS.md` and owner
   approval; semantics must match the interpreter (differential tests).
4. **C interop** through the same guard path; more physics units and joint
   types without breaking v0 programs.

## License

MIT — see [LICENSE](LICENSE).
