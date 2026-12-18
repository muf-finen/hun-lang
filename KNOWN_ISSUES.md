# KNOWN_ISSUES — HUN

Updated 2026-12-15 (v0.6.2). Open items only. For closed items see `CHANGELOG.md`.

## Safety
- (K-01 closed 2026-12-13, see `CHANGELOG.md`: `hold: zero` really sets the motor to 0 on a reject, and all motors on a trap; `keep` keeps the previous value.)

- The channels that D53 records (approved and merged in PR #45): an AI value can still affect another joint by one bit per round through `present(..)`/`guarded_ok(..)`, and through timing (`overruns()`). Comparing the AI value itself has been closed.

## Language limits
- **Indexing `name[i]` does not work yet**: the lexer does not accept `[` `]` (compile error `unexpected character '['`, fail-closed). The parser/checker/HIR/runtime layers already have an `Index` AST node, but there is no path to it from source yet, and the existing runtime reads `joints[i]` without using `name`. Its meaning must be decided before it is enabled (SPEC §10).
- (K-02 closed 2026-12-13, see `DECISIONS.md` D24: an AI value can be scaled by a dimensionless value and keeps its origin. Proposal × proposal, division by a proposal, and scaling by a value with a unit are still compile errors.)
- Reading a joint's current value must be wrapped in `present(<joint>)`, even after a `set` in the same block (the gate is compile-time, D35.5). The correct pattern is in AUTHOR_GUIDE §4.
- Deadlines are measured on the wall clock. They are not hard real-time.
- (Provider connected 2026-12-13, see `DECISIONS.md` D25: the `AiProvider` trait lets the host plug in the responder for `ai()` through the proposal channel only. There is no key or HTTP in the repo; a real external model is host code.)
- A host in the same process is treated as trusted. HUN is not a sandbox.

## Demo
- The friction grasp is sensitive to its parameters (`demo/mujoco_pick2.py`).
