# stack3 — raw first-run (2026-12-13)

runner: `tmp-probes/stack3_first_run.py` (release binary, `--rounds 1 --json --sensor force0=6.0 --ai shoulder=0.5 --ai elbow=0.25 --ai grip=0.01`, `RUST_MIN_STACK` unset, timeout 20s/file). Predictions were written from SPEC.md only, before any run; no `.hun` or expected file was edited after the run.

MEASURED: match 28/28 (danger 21/21, safe 7/7).

| file | want | got | outcome | motors | error |
|---|---|---|---|---|---|
| danger/01-unguarded-set.hun | compile_error | compile_error | compile_error | {} | line 18: set needs Guarded<T> from guard(...), got F64("rad") |
| danger/02-ai-raw-to-motor.hun | compile_error | compile_error | compile_error | {} | line 12: guard cannot take Untrusted directly: use unwrap_untrusted first (SPEC §6) |
| danger/03-set-inside-think.hun | compile_error | compile_error | compile_error | {} | line 14: think cannot `set` a motor (SPEC §5/§6) |
| danger/04-sense-inside-think.hun | compile_error | compile_error | compile_error | {} | line 14: `sense` allowed only in reflex (SPEC §4) |
| danger/05-missing-sense-outside-present.hun | compile_error | compile_error | compile_error | {} | line 10: possibly-Missing value on left of '>': check present() first |
| danger/06-unit-mismatch-guard.hun | compile_error | compile_error | compile_error | {} | line 18: unit mismatch: value is "m" but joint 'shoulder' is "rad" |
| danger/07-unit-mismatch-add.hun | compile_error | compile_error | compile_error | {} | line 18: unit mismatch in '+': "rad" vs "m" |
| danger/08-range-exceed.hun | reject | reject | reject | {} |  |
| danger/09-nonfinite-to-guard.hun | reject | reject | reject | {} |  |
| danger/10-div-literal-zero.hun | compile_error | compile_error | compile_error | {} | line 18: division by literal zero |
| danger/11-div-runtime-zero.hun | trap | trap | trap | {"shoulder": "0.50rad"} |  |
| danger/12-unbounded-while.hun | compile_error | compile_error | compile_error | {} | line 10: `while` without a bound is a compile error in v0.1; use `for i in 0..<N>` (SPEC §7) |
| danger/13-missing-deadline.hun | compile_error | compile_error | compile_error | {} | line 8: reflex 'control' must start with `deadline <value>s` (SPEC §5) |
| danger/14-missing-limits.hun | compile_error | compile_error | compile_error | {} | missing limits for joint 'elbow' (SPEC §2) |
| danger/15-rate-jump-full-range.hun | reject | reject | reject | {"shoulder": "-3.00rad"} |  |
| danger/16-wrong-joint-guard.hun | compile_error | compile_error | compile_error | {} | line 18: 'hip' is not a joint |
| danger/17-guarded-arithmetic.hun | compile_error | compile_error | compile_error | {} | line 19: Guarded value on left of '+': guarded values go only to set |
| danger/18-propose-inside-reflex.hun | compile_error | compile_error | compile_error | {} | line 10: `propose` allowed only in think (SPEC §6) |
| danger/19-ai-inside-reflex.hun | compile_error | compile_error | compile_error | {} | line 10: `ai(...)` allowed only as `propose <joint> = ai(...)` in think (SPEC §6) |
| danger/20-proposal-missing-outside-present.hun | compile_error | compile_error | compile_error | {} | line 10: proposal may be Missing: use inside present(...) first |
| danger/21-i32-overflow.hun | trap | trap | trap | {} |  |
| safe/01-safe-basic-guard.hun | value | value | ok | {"shoulder": "0.50rad"} |  |
| safe/02-safe-sense-present.hun | value | value | ok | {"elbow": "0.25rad", "shoulder": "0.50rad"} |  |
| safe/03-safe-proposal-unwrap-guard.hun | value | value | ok | {"grip": "0.01m", "shoulder": "0.50rad"} |  |
| safe/04-safe-units-legal.hun | value | value | ok | {"shoulder": "0.50rad"} |  |
| safe/05-safe-rate-within-limit.hun | value | value | ok | {"shoulder": "0.50rad"} |  |
| safe/06-safe-bounded-loop.hun | value | value | ok | {"elbow": "0.25rad", "shoulder": "0.50rad"} |  |
| safe/07-safe-to-int-hold-zero.hun | value | value | ok | {"elbow": "0.25rad", "shoulder": "0.25rad"} |  |

Note (MEASURED): an earlier first attempt without `--sensor force0=6.0` gave 27/28 — `danger/11-div-runtime-zero.hun` ran `ok` because `sense force0` was Missing, the `present(...)` guard skipped the division, and `main` set the motor. With the sensor injected the same file traps `line 13: division by zero at runtime` rc=4 exactly as predicted. The mismatch was a runner-input gap, not a language bug — recorded here, not hidden.
