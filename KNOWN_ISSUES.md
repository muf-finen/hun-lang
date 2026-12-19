# KNOWN_ISSUES — HUN

Updated 2026-12-18 (v0.10.0). Open items only. For closed items see `CHANGELOG.md`.

## Found by the 2026-12-19 audit (open)

Details, reproducers and the fix plan are in `docs/PROJECT_AUDIT.md` and `docs/ENGINEERING_ROADMAP.md`. In every case below the target joint's limits and rate cap still hold; what breaks is the rule named. Items already fixed on main (A-05, A-09, A-11, A-12, A-13 in part, A-23, A-25, A-27 to A-31) are in `CHANGELOG.md` [Unreleased].

- **The compile gate lets a name declared inside an `if` branch be used after it, with the type of the other branch (A-01, A-10, A-26).** Since A-25, a value in the wrong unit that reaches `guard` this way traps the program instead of moving the motor. Avoid declaring a name in both branches of an `if` and using it after.
- **`think` can set a motor through a duplicate `fn` name (A-02).** The effect check reads the last `fn f`, the interpreter runs the first. Do not declare two functions with the same name.
- **Prefix `!` is ignored (A-03).** `!x` means `x`. Do not use `!`; write the `else` branch instead.
- **Two AI origins in one expression cancel (A-04, A-06, A-07).** `a - b`, where `a` and `b` were commanded from their own proposals, is treated as a plain value and can drive a third joint. A same-value second `set` also clears a joint's AI origin.
- **Only the first `reflex` runs (A-08).** Later reflexes compile and never execute.
- **`if` conditions are not type-checked (A-14); `ratelimits` in `rad/s` means per round (A-15); joint limits accept infinite bounds (A-16).**
- **A joint commanded earlier in a round that then traps is reported `Held`, but the new command stands (A-17).** Whether a trapping round's sets should stand is an open decision.

## Safety
- (K-01 closed 2026-12-13, see `CHANGELOG.md`: `hold: zero` really sets the motor to 0 on a reject, and all motors on a trap; `keep` keeps the previous value.)

- The channels that D53 records (approved and merged in PR #45): an AI value can still affect another joint by one bit per round through `present(..)`/`guarded_ok(..)`, and through timing (`overruns()`). Comparing the AI value itself has been closed.

- No watchdog for a host that stops stepping. A `Session` acts only when the host calls `step`, so if the host loop hangs, the last commands stay on the motors until the motor driver's own timeout acts. `min_period:` (D67) covers steps that come too fast, not steps that stop coming. Keep a command timeout in the driver or firmware.
- `min_period:` (D67, D75) is checked at HUN's own release boundary: when a step's report reaches the host's thread. HUN does not see when the host writes to the hardware, so a host that holds replies and sends two together, or two sessions driving the same motors, are outside the check: each `open` starts a session whose first step is not checked (`InlineController::reopen` keeps the last release and is checked). On a fixed tick, the step's own time comes out of the interval, so set `min_period` below the tick minus the longest step and the timer jitter. It is a timing rule, not hard real time.
- In v0.10.0 the C ABI does not report per-joint outcomes (D69). The typed API and the ROS 2 bridge do; on v0.10.0 a C host has to read the step's `hold` lines to tell a held step from an applied one (SAFETY_CONTRACT N11). Fixed on main for the next release (D71): the `hun_session_step` JSON has the same `outcomes` list.
- In v0.10.0 `hold: zero` can command a motor outside its limits: a joint without `ratelimits` whose limits do not contain 0 is set to 0 on a reject, trap or missing sensor (SAFETY_CONTRACT N13). Fixed on main for the next release (D72): that configuration is a compile error.
- In v0.10.0 the C ABI (`hun_session_step`, `hun_run_json`) and the CLI (`--sensor s=nan`) pass a NaN sensor reading to the program as present: `present(sense s)` is true and the value is NaN, so a range check written as `x > a || x < b` lets it through (SAFETY_CONTRACT N15). Found by the #53 guard comparison (`docs/GUARD_COMPARISON.md`): through the C ABI, `cube6.hun` approved waypoints with an encoder reading missing in 19 of 50 `encoder_dropout` runs. Fixed on main for the next release (D76): they treat it as Missing, as the typed API does. On v0.10.0, a C or Python host should leave a non-finite reading out of `sensor_kv`, or the program should test `isfinite()`.
- `run_source` and `Session` in Rust still pass a NaN or infinite sensor value to the program as present (D76 left them alone because the frozen fault-injection tests pin that the value reaches `guard` and is rejected). A program that only compares the value can let it through. Rust hosts should use the typed API (`hun_interp::safety`), which treats it as Missing. `guard()` rejects a non-finite motor command on every path.
- In v0.10.0 run-time AI-origin tracking fails open in three shapes: arithmetic on the readbacks of two different AI-commanded joints (`a - b`) comes out plain and can drive a third joint; an unwrapped proposal plus another AI joint's readback (`unwrap_untrusted(proposal_a) + (b - b)`) is guarded as plain, so `a` then drives any joint; and a plain re-set with the same bits as a joint's AI value clears its origin. `guard` still checks finite, limits and rate on the joint it drives. Fixed on main for the next release (audit A-04, A-06, A-07, D78): such a mix is refused for every joint, and a same-bits re-set keeps the origin. On v0.10.0, guard each AI value straight to its own joint and do not combine readbacks of AI-commanded joints.
- In v0.10.0 prefix `!` is read and ignored, so `!x` means `x`: `if !present(sense f) { stop }` runs the stop on every good reading and never on a missing one (audit A-03). Do not use `!` on v0.10.0; write `if present(sense f) { ... } else { stop }`. Fixed on main for the next release (D79): `!` is a logical NOT on a bool, and any other operand is a compile error.
- In v0.10.0 a hostile program file can crash the process that checks it: 100,000 prefix `-` or 400,000 `!` overflow the stack (CLI exit 134, SIGSEGV in a C ABI host), and so do 120 nested parentheses that each hold a 500-operand chain. `hun_session_open` and `hun_session_close` also abort a C host when a worker thread cannot start (an address-space or thread limit). Fixed on main for the next release (audit A-11, A-12): compile errors, NULL from `hun_session_open`. On v0.10.0, check untrusted program files in a separate process.
- In Rust, `run_source`, `Session::open` and the typed API panic when a 64 MiB worker thread cannot start. The panic unwinds, so a Rust host can catch it; only the C ABI turns it into NULL or JSON. Each session holds one such thread, so the number of sessions a host can open is bounded by its address space or thread limit.
- `present(<sensor>)` with a bare sensor name is accepted in `think`, `main` and a `fn`, and the sensor's value can be read inside that branch, although SPEC §4 allows sensor reads only in a reflex. Outside `present(...)` a bare sensor or proposal name is a compile error since D82 (next release); on v0.10.0 it could also be read, compared and printed there. Read sensors with `sense` in a reflex.
- A sensor key spelled `ai:<joint>` is read as that joint's AI proposal when no `AiProvider` is set (the legacy D17 channel). It still has to pass `guard`, but a host cannot use that name for a real sensor. Pinned by `gap_sensor_map_key_ai_prefix_acts_as_a_proposal_but_stays_guarded`.

## Performance and memory
- A `Session` step costs about 25 to 40 µs more than the round itself, because each step crosses to a worker thread. Tail latency on a general-purpose OS can reach milliseconds (`docs/BENCHMARKS.md`).
- `hun-interp --rounds N` and `run_source` share one fuel budget across all rounds of a run, so a very long one-shot run traps on fuel (`arm3_sensor` a little past 100,000 rounds). Use a `Session` for long-running control (D65).

## Language limits
- An expression may nest parentheses, calls and prefix `-`/`!` at most 128 deep, one operator chain may have at most 512 operands, and one expression tree may be at most 4,096 levels deep (each chain operand adds a level). Past any of these the program is a compile error. The limits keep every pass inside its 64 MiB worker stack; split a huge expression into several `let` statements.
- **Indexing `name[i]` does not work yet**: the lexer does not accept `[` `]` (compile error `unexpected character '['`, fail-closed). The parser/checker/HIR/runtime layers already have an `Index` AST node, but there is no path to it from source yet, and the existing runtime reads `joints[i]` without using `name`. Its meaning must be decided before it is enabled (SPEC §10).
- (K-02 closed 2026-12-13, see `DECISIONS.md` D24: an AI value can be scaled by a dimensionless value and keeps its origin. Proposal × proposal, division by a proposal, and scaling by a value with a unit are still compile errors.)
- Only a condition that is exactly `present(x)` narrows `x`, and only in its then-branch. `if !present(x) { ... } else { read x }` is a compile error (D79): narrowing the else-branch of `!present(x)` is not supported. Write `if present(x) { read x } else { ... }`.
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
- The audit log (D74) exists only in the bridge. A typed-API or C ABI host writes its own record from `StepReport` or the step JSON.
- The audit log is flushed to the operating system on every record but not synced to disk, so a power cut can lose the last records. It has no rotation (about 0.8 KB per step, 3.3 GB a day at 50 Hz): start a new file by restarting the bridge with another path. Its SHA-256 chain shows edited and removed lines inside a session, but not the removal of a session's last records or of whole sessions: what is left still chains. `--replay` names every session with no `close` record as incomplete and still exits 0 for that alone, because a host that ends without `close` leaves the same picture. A session removed whole leaves no trace. Whoever can write the file can rewrite the whole chain. The `source` label is the host's claim.
- With `--audit-log`, a full disk or any failed write stops the bridge, and the robot gets no new commands until it is restarted.
- The demo program `arm3.hun` checks only that each sensor is present, not that it agrees with the last command, so a sensor far from the commanded position does not stop a move.
