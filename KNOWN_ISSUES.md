# KNOWN_ISSUES — HUN

Updated 2026-12-18 (v0.9.0). Open items only. For closed items see `CHANGELOG.md`.

## Safety
- (K-01 closed 2026-12-13, see `CHANGELOG.md`: `hold: zero` really sets the motor to 0 on a reject, and all motors on a trap; `keep` keeps the previous value.)

- The channels that D53 records (approved and merged in PR #45): an AI value can still affect another joint by one bit per round through `present(..)`/`guarded_ok(..)`, and through timing (`overruns()`). Comparing the AI value itself has been closed.

- `hold: zero` logs `HOLD(zero) (missing sensor)` even for rate-limited joints, which it keeps (D39). The motor value is right; the log line overstates what happened.
- No watchdog for a host that stops stepping. A `Session` acts only when the host calls `step`, so if the host loop hangs, the last commands stay on the motors until the motor driver's own timeout acts. `min_period:` (D67) covers steps that come too fast, not steps that stop coming. Keep a command timeout in the driver or firmware.
- A sensor key spelled `ai:<joint>` is read as that joint's AI proposal when no `AiProvider` is set (the legacy D17 channel). It still has to pass `guard`, but a host cannot use that name for a real sensor. Pinned by `gap_sensor_map_key_ai_prefix_acts_as_a_proposal_but_stays_guarded`.

## Performance and memory
- A `Session` step costs about 25 to 40 µs more than the round itself, because each step crosses to a worker thread. Tail latency on a general-purpose OS can reach milliseconds (`docs/BENCHMARKS.md`).
- `hun-interp --rounds N` and `run_source` share one fuel budget across all rounds of a run, so a very long one-shot run traps on fuel (`arm3_sensor` a little past 100,000 rounds). Use a `Session` for long-running control (D65).

## In v0.9.0, fixed on main for the next release
These stay in the released v0.9.0 and are fixed on `main`. They move to `CHANGELOG.md` with the next release.
- Step rate (D67): `ratelimits` caps travel per control round, not per second (SAFETY_CONTRACT N9). On v0.9.0, 10 steps sent back to back to `integrations/ros2/arm3.hun` (0.2 rad per round) moved `j1` 2.0 rad in about 1 ms, all accepted. Fixed on main for the next release (D67): a robot that declares `min_period:` gets early `Session` steps rejected. Programs that do not declare it behave as before.
- Held steps (D69): when a sensor the program reads is missing, HOLD applies but the step's verdict is `Accepted` (SAFETY_CONTRACT N11). On v0.9.0 a host that logs only the verdict records a held step as applied. Fixed on main for the next release (D69): `StepReport::outcomes` and the bridge's `outcomes` list say per joint whether it was commanded, held, rejected or unchanged. The C ABI session step JSON has the same `outcomes` list (D71).
- AI origin (D69 review): in v0.9.0 and earlier, a joint holding its own AI value could read back as a plain value after the program guarded a plain value for it (`let g1 = guard(ai, j)` then `let g2 = guard(0.1rad, j)`, `set j = g1`) or after a second `set` was rejected. That value could then pass `guard` for another joint (SAFETY_CONTRACT S5). Fixed on `main` for the next release: `set`, not `guard`, marks the joint.
- Memory (D68): in v0.9.0 and earlier, every consumed AI proposal is remembered for the rest of the run or session (so it can never be used twice), and the record is never pruned. Memory grows with the number of consumed proposals: about 35 MiB after 100,000 rounds of `mujoco_pick3`, in both the interpreter and the compiled binary (`docs/BENCHMARKS.md`). The ROS 2 bridge with 3 AI proposals per step rose from about 3 MB to 108 MB over 400,000 steps. Fixed on `main` for the next release (D68): the record is emptied each round and any AI value from an earlier round counts as spent. The bridge then stayed at about 3 MB over 1,000,000 steps, and 100,000 rounds of `mujoco_pick3` peak at 11 MiB in both the interpreter and the compiled binary.

## Language limits
- **Indexing `name[i]` does not work yet**: the lexer does not accept `[` `]` (compile error `unexpected character '['`, fail-closed). The parser/checker/HIR/runtime layers already have an `Index` AST node, but there is no path to it from source yet, and the existing runtime reads `joints[i]` without using `name`. Its meaning must be decided before it is enabled (SPEC §10).
- (K-02 closed 2026-12-13, see `DECISIONS.md` D24: an AI value can be scaled by a dimensionless value and keeps its origin. Proposal × proposal, division by a proposal, and scaling by a value with a unit are still compile errors.)
- Reading a joint's current value must be wrapped in `present(<joint>)`, even after a `set` in the same block (the gate is compile-time, D35.5). The correct pattern is in AUTHOR_GUIDE §4.
- Deadlines are measured on the wall clock. They are not hard real-time.
- (Provider connected 2026-12-13, see `DECISIONS.md` D25: the `AiProvider` trait lets the host plug in the responder for `ai()` through the proposal channel only. There is no key or HTTP in the repo; a real external model is host code.)
- A host in the same process is treated as trusted. HUN is not a sandbox.

## Demo
- The friction grasp is sensitive to its parameters (`demo/mujoco_pick2.py`).

## ROS 2 integration
- The Python node stamps sensors and proposals with the time it receives them, not the message header stamp, so a message delayed in transit counts as fresh (`hun_safety_node.py`).
- The node re-sends the latest AI target to the bridge as a new proposal on every tick until `proposal_timeout` (0.5 s, 25 ticks at 50 Hz). Consume-once (S6) applies per proposal, so HUN cannot tell these apart.
- `BridgeClient` reads the bridge's reply with a blocking `readline()` and no timeout. If the bridge hangs, the node's timer stops and nothing is published; the controller keeps its last command.
- None of the three is covered by `tests/fault_injection.rs`, and the node has only run against a stub `rclpy` in CI.
- The demo program `arm3.hun` checks only that each sensor is present, not that it agrees with the last command, so a sensor far from the commanded position does not stop a move.
