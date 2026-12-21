# HUN known issues

Updated 2026-12-22 (v0.13.0). Open items only. For closed items see `CHANGELOG.md`; what v0.12.0 closed is in its 0.12.0 section. v0.13.0 closes no item.

[Safety](#safety) · [Performance and memory](#performance-and-memory) · [Language limits](#language-limits) · [Demo](#demo) · [ROS 2 integration](#ros-2-integration) · [Test tooling](#test-tooling) · [All documents](docs/README.md)

## Safety
- (K-01 closed 2026-12-13, see `CHANGELOG.md`: `hold: zero` really sets the motor to 0 on a reject, and all motors on a trap; `keep` keeps the previous value.)

- The channels that D53 and D89 leave open: an AI provider can still affect another joint through timing, because `overruns()` counts think overruns and the provider's response time moves them; and through `present(<joint>)`, which tells whether a joint has ever been commanded (it changes at most once per run). Comparing the AI value (D53), `present(proposal_<j>)` and `guarded_ok(<j>)` (D89) are closed. Closing `overruns()` would refuse every program that reacts to overruns on another joint, including a safety stop; separate think and reflex counters would be needed first.

- A `ratelimits` row written with a time unit, such as `a: 2.0rad/s`, compiles and means 2.0 rad per round, not per second (audit A-15). SPEC section 6 does not list that spelling. On v0.12.0, a program with that row whose reflex commands `guard(2.0rad, a)` after `main` set 0.0rad ends `ok` with `a` at 2.00rad after one round. Write the cap per round, in the joint's own unit, and use `min_period:` to bound how often rounds run.
- When a step commands a joint and then traps, the typed API reports the joint `Held`, but `StepReport::commands` carries the new value from before the trap, and that value stands under `hold: keep` (audit A-17). Seen on v0.12.0 with a reflex that guards two AI proposals and then traps on `to_int(1.5)`: both joints are `Held` and `commands` holds the new targets. SPEC section 11 does not say whether a trapping round's commands stand; this needs an owner decision. Each of those values passed `guard` before the trap. A host that must not send a trapping step's new targets should check `verdict` before it sends `commands`.
- No watchdog for a host that stops stepping. A `Session` acts only when the host calls `step`, so if the host loop hangs, the last commands stay on the motors until the motor driver's own timeout acts. `min_period:` (D67) covers steps that come too fast, not steps that stop coming. Keep a command timeout in the driver or firmware.
- `min_period:` (D67, D75) is checked at HUN's own release boundary: when a step's report reaches the host's thread. HUN does not see when the host writes to the hardware, so a host that holds replies and sends two together, or two sessions driving the same motors, are outside the check: each `open` starts a session whose first step is not checked (`InlineController::reopen` keeps the last release and is checked). On a fixed tick, the step's own time comes out of the interval, so set `min_period` below the tick minus the longest step and the timer jitter. It is a timing rule, not hard real time.
- `run_source` and `Session` in Rust still pass a NaN or infinite sensor value to the program as present (D76 left them alone because the frozen fault-injection tests pin that the value reaches `guard` and is rejected). A program that only compares the value can let it through. Rust hosts should use the typed API (`hun_interp::safety`), which treats it as Missing. `guard()` rejects a non-finite motor command on every path.
- In Rust, `run_source`, `Session::open` and the typed API panic when a 64 MiB worker thread cannot start. The panic unwinds, so a Rust host can catch it; only the C ABI turns it into NULL or JSON. Each session holds one such thread, so the number of sessions a host can open is bounded by its address space or thread limit.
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
- D86 drops a late reflex round's commands only in a `Session`. The CLI, `run_source`, `hun_run_json` and the `--compile` binary simulate rounds and only count overruns.
- TODO (D86): a run of late rounds holds for up to 9 rounds before the 10th traps, and the 10 is fixed. Let a robot set its own limit of consecutive misses, derived from its fault-tolerant time interval (FTTI), so that it reaches a safe stop in time.
- Under `hold: keep`, a joint declared in a rate unit (for example `rad/s`) keeps its last speed on a trap, a reject or a missing sensor, because `keep` keeps the last value that passed guard. D86 handles only a late round. Until this is decided, give such a joint `hold: zero` without `ratelimits` or a driver-side timeout.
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

## Test tooling
- `scripts/mutation_smoke.py` and `scripts/evolution_loop.py` report `KILLED` for every mutation, even with no mutation applied (audit A-18). Their scratch copy leaves out `benches/`, so cargo cannot read `Cargo.toml` (`can't find hun_bench bench`) and the script counts that failure as a caught mutation. Checked on 2026-12-22 by running `cargo test` in both layouts with no mutation. Do not quote a mutation score from either script until this is fixed. CI does not run them.
