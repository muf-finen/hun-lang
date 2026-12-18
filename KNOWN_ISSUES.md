# KNOWN_ISSUES — HUN

Updated 2026-12-15 (v0.6.2). Open items only. For closed items see `CHANGELOG.md`.

## Safety
- (K-01 closed 2026-12-13, see `CHANGELOG.md`: `hold: zero` really sets the motor to 0 on a reject, and all motors on a trap; `keep` keeps the previous value.)

- The channels that D53 records (approved and merged in PR #45): an AI value can still affect another joint by one bit per round through `present(..)`/`guarded_ok(..)`, and through timing (`overruns()`). Comparing the AI value itself has been closed.

- `hold: zero` logs `HOLD(zero) (missing sensor)` even for rate-limited joints, which it keeps (D39). The motor value is right; the log line overstates what happened.
- A sensor key spelled `ai:<joint>` is read as that joint's AI proposal when no `AiProvider` is set (the legacy D17 channel). It still has to pass `guard`, but a host cannot use that name for a real sensor. Pinned by `gap_sensor_map_key_ai_prefix_acts_as_a_proposal_but_stays_guarded`.

## Performance and memory
- Every consumed AI proposal is remembered for the rest of the run or session (so it can never be used twice), and the record is never pruned. Memory grows with the number of consumed proposals: about 35 MiB after 100,000 rounds of `mujoco_pick3`, in both the interpreter and the compiled binary (`docs/BENCHMARKS.md`). Pruning it safely needs a design decision.
- A `Session` step costs about 25 to 40 µs more than the round itself, because each step crosses to a worker thread. Tail latency on a general-purpose OS can reach milliseconds (`docs/BENCHMARKS.md`).
- `hun-interp --rounds N` and `run_source` share one fuel budget across all rounds of a run, so a very long one-shot run traps on fuel (`arm3_sensor` a little past 100,000 rounds). Use a `Session` for long-running control (D65).

## Language limits
- **Indexing `name[i]` does not work yet**: the lexer does not accept `[` `]` (compile error `unexpected character '['`, fail-closed). The parser/checker/HIR/runtime layers already have an `Index` AST node, but there is no path to it from source yet, and the existing runtime reads `joints[i]` without using `name`. Its meaning must be decided before it is enabled (SPEC §10).
- (K-02 closed 2026-12-13, see `DECISIONS.md` D24: an AI value can be scaled by a dimensionless value and keeps its origin. Proposal × proposal, division by a proposal, and scaling by a value with a unit are still compile errors.)
- Reading a joint's current value must be wrapped in `present(<joint>)`, even after a `set` in the same block (the gate is compile-time, D35.5). The correct pattern is in AUTHOR_GUIDE §4.
- Deadlines are measured on the wall clock. They are not hard real-time.
- (Provider connected 2026-12-13, see `DECISIONS.md` D25: the `AiProvider` trait lets the host plug in the responder for `ai()` through the proposal channel only. There is no key or HTTP in the repo; a real external model is host code.)
- A host in the same process is treated as trusted. HUN is not a sandbox.

## Demo
- The friction grasp is sensitive to its parameters (`demo/mujoco_pick2.py`).
