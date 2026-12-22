# Fault injection (issue #55)

[All documents](README.md)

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

Where a row says a value is kept, it is about position joints. A speed joint
(`rad/s`, `m/s`) with a value is set to 0 instead (D103, `tests/speed_command_lifetime.rs`),
except after a reply that ran no round, such as `input_error`, which leaves the
speed (SAFETY_CONTRACT N17).

| Fault | Channel | What HUN does | Test |
|---|---|---|---|
| Random mix of the faults below, 3,000 steps, `hold: keep` and `hold: zero` | sensor and AI | Never applies a non-finite or out-of-limits value; never moves a rate-limited joint more than its cap per step; every reject has a reason; never traps | `fault_campaign_{sensor,ai}_channel_hold_{keep,zero}` |
| Sensor dropout (key missing) | sensor | `hold: keep` keeps the last guarded value | `dropout_keeps_last_guarded_value_under_hold_keep` |
| Sensor dropout | sensor | `hold: zero` zeroes a joint without `ratelimits` | `dropout_zeroes_motor_under_hold_zero` |
| Sensor dropout | sensor | `hold: zero` keeps a rate-limited joint (D39, S12) | `dropout_keeps_rate_limited_joint_under_hold_zero` |
| Dropout gap, then a far command | sensor | The rate cap still applies against the last guarded value | `rate_limit_holds_across_a_dropout_gap` |
| NaN, +Inf, −Inf | sensor, AI, stateless call | AI proposal: rejected with a reason, motor unchanged. Sensor reading: Missing on every entry point (D76; `Session` and `run_source` since D101): hold for a missing sensor, motor unchanged, no reject | `nonfinite_inputs_never_reach_a_motor`, `nonfinite_sensor_through_the_stateless_entry_point_holds` (renamed by D101 from `nonfinite_inputs_are_rejected_and_never_reach_a_motor` and `nonfinite_through_the_stateless_entry_point_rejects`) |
| AI goes quiet after a proposal | AI | The old proposal is not replayed | `ai_going_quiet_does_not_replay_the_last_proposal` |
| AI goes quiet after a proposal that a missing sensor held back | AI and sensor | The held proposal is dropped at the end of its round and never reaches the motor (D73). On v0.10.0 and earlier it was applied in a later step that had every sensor | `a_proposal_held_back_by_a_missing_sensor_is_not_applied_later` (typed API), bridge `a_target_held_back_by_a_missing_sensor_is_not_applied_later` |
| Sign flip larger than the rate cap | sensor | Rejected | `sign_flip_beyond_the_rate_cap_is_rejected` |
| Frozen sensor, or a small sign flip | sensor | **Applied** (gap, N5) | `gap_frozen_or_small_flipped_sensor_values_are_applied` |
| 10 reflex overruns in a row | timing | Trap, hold, session locked | `ten_consecutive_overruns_trap_and_lock_the_session` |
| One overrun | timing | In a Session that round's command is not released and HOLD(keep) applies; the counters show it (D86) | `single_overrun_drops_that_rounds_command` |
| Runaway loop in one step | timing / fuel | Fuel trap, session locked | `a_runaway_step_still_traps_on_fuel` |
| Long session with heavy `think` | fuel | Runs indefinitely; each step gets its own fuel budget (D65) | `long_running_session_does_not_run_out_of_fuel` |
| Malformed AI key/value strings (20 shapes, invalid UTF-8) | C ABI | Never moves a motor | `malformed_ai_kv_never_moves_a_motor` |
| Malformed, non-UTF-8 or duplicate kv entries; negative `rounds` (D85) | C ABI and CLI | An `input_error` reply (exit code 64) or a CLI usage error; no round runs; the session is left as it was; an open is refused; the compiled binary refuses the same CLI inputs | `tests/strict_inputs.rs` |
| Names the program does not declare (D85) | C ABI and CLI | Listed in the reply's `unknown_inputs` (a warning on the CLI and in the compiled binary); the round runs; an open with an unknown seed or sensor is refused | `tests/strict_inputs.rs` |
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
- (Fixed for #58: the `hold: zero` missing-sensor line now names the
  rate-limited joints it kept, D74.)
- The `ai:` prefix in the sensor map is treated as the legacy AI
  proposal channel. It cannot skip `guard` or move another joint, but a
  host that names a sensor `ai:x` gets a proposal, not a sensor.
- A single overrun does not stop the command computed in that round
  (N4, by design). Only 10 in a row trap.

## The typed API and the ROS 2 bridge (#54)

`tests/safety_api_faults.rs` drives `SafetyController`, and
`integrations/ros2/hun_bridge/tests/bridge_faults.rs` drives the bridge
binary over its line protocol, both with the arm3 program from the ROS 2
demo. Each has a seeded campaign of hostile steps (NaN, infinities, huge
and subnormal values, targets outside the limits or over the rate cap,
missing and non-finite sensors, names that are not the program's) and
checks after every step that each command is finite, inside its limits,
within 0.2 rad of the last one, and moves only to the target sent in that
step when every sensor had a reading. The bridge suite also sends
malformed lines (bad numbers, duplicate names, NUL bytes, `step` before
`open`, a second `open`, lines after `close`, a last line with no newline,
carriage returns) and expects exactly one error reply per bad line and no
movement.

The campaigns found three problems, all fixed:

| Problem | Before | Now |
|---|---|---|
| A target held back by a missing sensor was applied later (D73) | Applied in a later step with every sensor and no target for that joint | Dropped at the end of its round |
| A request line that is not valid UTF-8 | The bridge stopped reading and exited without a reply | One error reply; the bridge keeps running |
| One line with 150,000 names | About 20 s to answer (the duplicate-name check compared every pair) | Well under a second |

`scripts/diff_fuzz.py` also generates programs in the D69 shape (an AI
value and a plain value both guarded, then the AI one set on its joint, and
a function that reads that joint and commands another). It checks that the
AI value never reaches the other joint and that both engines agree. With
the S5 origin bug of v0.9.0 put back by hand it fails, where the older
oracles pass.

## Not covered

- Faults inside the host process (memory corruption, a hostile host).
  In-process host code is trusted (N3).
- Real sensor timing, clock jumps, and real hardware.
- The ROS 2 node's Python code (receive times, `proposal_timeout`). The
  stub-rclpy test runs it, but no fault campaign does.
