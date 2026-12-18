# Fault injection (issue #55)

`tests/fault_injection.rs` feeds a running HUN session the faults a robot
host actually produces and checks that HUN fails closed the way
`SAFETY_CONTRACT.md` says. It runs with the rest of the tests
(`cargo test`, and so `scripts/gate.sh` and CI).

```
cargo test --release --test fault_injection
```

The property every test checks: a motor only ever takes a value that passed
`guard` in that step. If the input is bad, the step is rejected with a
reason, the hold policy applies, or the session traps and locks.

Tests whose names start with `gap_` pin behaviour HUN does not protect
against. They exist so that a change in that behaviour shows up as a test
failure and the docs get updated. They are not safety claims.

## Fault matrix

| Fault | Channel | What HUN does | Test |
|---|---|---|---|
| Random mix of the faults below, 3,000 steps, `hold: keep` and `hold: zero` | sensor and AI | Never applies a non-finite or out-of-limits value; never moves a rate-limited joint more than its cap per step; every reject has a reason; never traps | `fault_campaign_{sensor,ai}_channel_hold_{keep,zero}` |
| Sensor dropout (key missing) | sensor | `hold: keep` keeps the last guarded value | `dropout_keeps_last_guarded_value_under_hold_keep` |
| Sensor dropout | sensor | `hold: zero` zeroes a joint without `ratelimits` | `dropout_zeroes_motor_under_hold_zero` |
| Sensor dropout | sensor | `hold: zero` keeps a rate-limited joint (D39, S12) | `dropout_keeps_rate_limited_joint_under_hold_zero` |
| Dropout gap, then a far command | sensor | The rate cap still applies against the last guarded value | `rate_limit_holds_across_a_dropout_gap` |
| NaN, +Inf, −Inf | sensor, AI, stateless call | Rejected with a reason, motor unchanged | `nonfinite_inputs_are_rejected_and_never_reach_a_motor`, `nonfinite_through_the_stateless_entry_point_rejects` |
| AI goes quiet after a proposal | AI | The old proposal is not replayed | `ai_going_quiet_does_not_replay_the_last_proposal` |
| Sign flip larger than the rate cap | sensor | Rejected | `sign_flip_beyond_the_rate_cap_is_rejected` |
| Frozen sensor, or a small sign flip | sensor | **Applied** (gap, N5) | `gap_frozen_or_small_flipped_sensor_values_are_applied` |
| 10 reflex overruns in a row | timing | Trap, hold, session locked | `ten_consecutive_overruns_trap_and_lock_the_session` |
| One overrun | timing | **That round's command is applied**; only the counter shows it (gap, N4) | `gap_single_overrun_still_applies_that_rounds_command` |
| Runaway loop in one step | timing / fuel | Fuel trap, session locked | `a_runaway_step_still_traps_on_fuel` |
| Long session with heavy `think` | fuel | Runs indefinitely; each step gets its own fuel budget (D65) | `long_running_session_does_not_run_out_of_fuel` |
| Malformed AI key/value strings (20 shapes, invalid UTF-8) | C ABI | Never moves a motor | `malformed_ai_kv_never_moves_a_motor` |
| NULL pointers, invalid UTF-8, bad seeds, forged handles | C ABI | Open returns NULL; step returns trap JSON; nothing moves; no crash | `c_abi_null_and_invalid_arguments_fail_closed` |
| 2,000 hostile steps on one handle | C ABI | Session stays usable and guarded | `c_abi_session_survives_a_stream_of_hostile_steps` |
| Small integer passed as a handle (0x1, 0x2, …) | C ABI | Never reaches a live session (D64) | `small_integer_handles_never_reach_a_live_session` |
| `ai:<joint>` key in the sensor map | sensor | **Acts as an AI proposal** for that joint, still guarded (gap) | `gap_sensor_map_key_ai_prefix_acts_as_a_proposal_but_stays_guarded` |
| HOLD and reject reasons in a long session | Session output | Each step lists only its own events (D63) | `session_step_hold_lists_only_this_steps_events`, `session_step_reject_reasons_list_only_this_steps_events` |

## What the suite found

Three problems, all in the `Session` and C ABI layer that a host uses for
a control loop. None of them let an unguarded value reach a motor. Each was
fixed with a test that failed first; the raw first-run output is kept in
`_internal/` (not in git, per AGENTS.md).

1. D63: a session's `hold` list grew forever. `Session::step` returned
   every HOLD event since the session opened, not just this step's, and
   `reject_reasons` repeated stale entries. A host reading `hold` to decide
   whether this step held got the wrong answer after the first hold, and
   the per-step cost grew with session age (about 98 µs to 420 µs p50 over
   10,000 dropout steps). Now each step reports only its own events; the
   counters (`rejects`, `overruns`) stay cumulative as before.
2. D64: C ABI handles were easy to hit by accident. The first session
   in a process got handle value `0x1`, and later ones were small packed
   integers. A host that passed `1` or an uninitialised index by mistake
   stepped, and could close, a real session. Handles are now XORed with a
   per-process key and have the top bit set. The registry check is
   unchanged, so a stale or forged handle is still refused.
3. D65: every long session eventually trapped. Fuel (the budget that
   stops runaway loops) was counted over the session's whole life, so any
   session trapped after a fixed number of steps: about 200,000 steps for
   `arm3_sensor`, and 499 steps for a `think` with a 10,000-step loop. A
   session now gets a fresh budget each step. A single runaway step still
   traps. The CLI and `run_source` keep one budget per run, as before.

## Not fixed, reported

- Consumed AI proposals are remembered forever. To make sure a proposal
  is used at most once, the interpreter (and the compiled code) records
  every consumed one and never drops the record. Memory grows with the
  number of consumed proposals; see `docs/BENCHMARKS.md`. Pruning it safely
  needs a design decision.
- `HOLD(zero) (missing sensor)` is logged for rate-limited joints that
  `hold: zero` does not zero (D39). The motor is right; the log line
  overstates what happened.
- The `ai:` prefix in the sensor map is treated as the legacy AI
  proposal channel. It cannot skip `guard` or move another joint, but a
  host that names a sensor `ai:x` gets a proposal, not a sensor.
- A single overrun does not stop the command computed in that round
  (N4, by design). Only 10 in a row trap.

## Not covered

- Faults inside the host process (memory corruption, a hostile host).
  In-process host code is trusted (N3).
- Real sensor timing, clock jumps, and real hardware.
- The ROS 2 bridge (D62) and the typed Rust API (D61) directly. The API
  wraps `Session`, so the fixes above apply to it: its per-round
  `reject_reasons` and `hold_evidence` now hold only that round's entries.
