# HUN — a programming language for robot/AI brains

> *Hungarian? No. หุ่น = "robot" in Thai.* A new, safety-first language for
> robot control, built from scratch: its own lexer, parser, type/unit checker
> and interpreter in Rust (std only, no LLVM).

[![CI](https://github.com/muf-finen/hun-lang/actions/workflows/ci.yml/badge.svg)](https://github.com/muf-finen/hun-lang/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

## Why HUN exists

Robot programs fail in ways general-purpose languages don't even name:
adding radians to seconds, dividing by a sensor period of zero, letting a
NaN sail through a safety check, or letting raw AI output drive a motor.
HUN makes those mistakes unrepresentable or loudly rejected:

- **Units are types** — `0.5rad + 2.0s` is a compile error; `N × m = J` is fine.
- **The only path to a motor is `guard()`** — every value (human-written or
  AI-proposed) must pass finite + range + unit checks before `set`.
- **AI output is `Untrusted<T>`** — it cannot reach a motor directly, ever.
  It flows `propose → present → unwrap_untrusted → guard → set`.
- **Two clocks** — `reflex` (deadline-bound fast loop) and `think` (slow
  planner) cannot write each other's state.
- **Stop means HOLD, not drop** — on trap/reject the robot *keeps its last
  guarded pose* (`hold: keep`, the default) instead of cutting torque and
  dropping the load. `hold: zero` is opt-in per robot.
- **Missing sensor ≠ crash** — sensors and proposals are `Value | Missing`;
  using a possibly-missing value without `present()` is a compile error.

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

## Language status

![HUN MuJoCo pick demo: arm descends under guard, pinches, and lifts the cube (weld grasp mode, disclosed in demo/mujoco_pick2.py)](demo/pick2_sheet.png)

| Phase | Done |
|---|---|
| SPEC v0 / v0.1 / v0.2 (`SPEC.md`) | ✅ |
| Lexer + parser + typed-HIR safety gate + interpreter (Rust, std only) | ✅ (`hir.rs` is the sole compile gate since B23; AST checker code kept for differential/rollback) |
| Safety test suites: dangerous 20 + safe 10, twice (independent fresh-context sets) | ✅ 20/20 + 10/10 both |
| Open-task probes (20) vs untouched baselines | ✅ kind-matched per `DECISIONS.md` D10 |
| Code generation (no LLVM yet) | 🚧 roadmap |
| Simulator bridge (MuJoCo) — first goal: order a simulated arm to pick an object | ✅ slice 2: IK descent + tendon pinch + lift (`demo/mujoco_pick2.py`, picture above). Friction-only lift is the measured default (`GRASP=friction`, cube_lift=+0.066 m, weld off; 5/5 positions, median +0.066 m); weld mode (disclosed, median +0.183 m) is opt-in via `GRASP=weld` — see demo notes |
| C library calls | 🚧 roadmap |

## Evidence (real runs, saved in repo)

- `safety-tests/` + `safety-tests-v2/` — two independent dangerous/safe suites,
  raw first-run results kept *before* any fix: dangerous **20/20 rejected**,
  safe **10/10 accepted** in both suites. `safety-tests/TABLE.md` maps every
  dangerous file to the exact error line it produced.
- `self-study/` — 10 small robot-control exercises written in Python and Rust
  and actually executed; `ERRATA.md` recounts silent-vs-caught errors from the
  raw logs (no cherry-picking).
- `DECISIONS.md` — every design decision with its reason, including where we
  *deviate* from the comfortable default.
- `tasks/open/` — 20 open tasks with Python + Rust baselines that were run and
  matched before HUN existed; HUN is then measured against them *without
  editing the tasks*.

## Build & run gates locally

```bash
cargo build
./target/debug/hun-interp --help        # usage, options, exit codes
./target/debug/hun-interp --version     # hun-interp 0.2.0
./target/debug/hun-interp examples/hello.hun --json
# {"schema":1,"outcome":"ok","lines":["6.00J","2.00m/s"],...}
```

```bash
cargo build
# dangerous suites must be rejected, safe suites must run:
for f in safety-tests/danger/*.hun safety-tests-v2/danger/*.hun; do
  ./target/debug/hun-interp "$f" >/dev/null 2>&1; test $? -ne 0 || echo "NOT REJECTED: $f"
done
```

## Documentation & deployment

- **Docs site source:** `docs/index.html` (single file, no build step).
  Publish it once manually — repo owners only (the workflow token cannot
  create a Pages site): **Settings → Pages → Build and deployment →
  Source: GitHub Actions**, then re-run the *Pages (docs)* workflow.
  Expected URL: `https://muf-finen.github.io/hun-lang/` (workflow is ready).
- **Releases:** push a `v*` tag (or run *Release* workflow manually) →
  multi-platform binaries (Windows/Linux/macOS x86-64) with SHA-256 files,
  published by `.github/workflows/release.yml`. First release: `v0.1.0`.
- **CI gates:** `.github/workflows/ci.yml` on every push/PR.

## Roadmap (contributions welcome)

1. **MuJoCo bridge** — drive a simulated arm to pick an object (phase-1 goal).
2. **Codegen without LLVM** — direct x86-64 emission or Cranelift evaluation.
3. **C interop** — call C libraries through the same guard path.
4. More physics units and richer joint types, without breaking v0 programs.

See `SPEC.md` for the full v0.2 specification and `DECISIONS.md` for rationale.

## License

MIT — see [LICENSE](LICENSE).
