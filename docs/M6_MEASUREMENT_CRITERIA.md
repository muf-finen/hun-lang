# M6 AI brain — measurement criteria written before code (approved by the owner 2026-12-15)

> English translation (D60). The owner approved the Thai text of this document (D46). This translation changes no criterion, figure or ID. If the wording here and the approved Thai text ever disagree, the Thai text recorded in D46/D60 decides.

Status: **approved criteria; no M6 code yet.** The project owner approved this document as drafted, sha256 `98844dbf35ad1c2e490e39d210e5fbee1cce9b1b5855820dc79719e88e244807` (recorded in DECISIONS D46). Planning perception/memory/planning code one slice at a time per §6 may start, but M6 must not be claimed as finished or passing until it has been measured with a real set per §5. Following item 3 of the work order, this document sets out, before any work starts, "what the tasks measure, which values pass, and what must always pass through guard".

Deciding references: SPEC.md (especially §4 sensors, §5 reflex/think, §6 the AI path, §9 outcome, §11 HOLD), SAFETY_CONTRACT.md (S1–S15, N1–N8), DECISIONS.md (D35.8/D44 measurement system, D40 Session, D42 consume-once/spent-episode), AGENTS.md invariants 1–8, and the current demo evidence `demo/mujoco_pick2.py` + `demo/mujoco_pick3.py` (every waypoint goes through `propose -> unwrap -> guard -> set`, `cube_lift` is printed from a real run, and nothing is claimed beyond the numbers).

## 0. Measurement principles enforced in every layer (M6 may not go below these)

1. **Measure only with the frozen harness v3** (`scripts/measure_v3.py`, D44): the input-name table lives in the per-case data file with no regex guessing of names, the value actually commanded is compared with `motors_exact`, every task has at least one case that injects a real value, built-in mutations must be caught, and results are split four ways + tokens (`correct_first`, `silent_wrong`, `caught_wrong`, `early_stop_hold`, `tokens_total`). A real measurement set must freeze harness+set with sha256 before the author sees the tasks, and the harness must not be edited after seeing that set's results (an edit spoils the set; only a new set can replace it)
2. **A real measurement set must consist of unseen tasks**: the task creator has not seen SPEC or this M6 document, SPEC+harness are locked by sha256 before the tasks are created, and a fresh author reads only approved documents, writes once, and is measured. A training set whose results the creator has seen cannot decide anything at the language level. Never claim parity with or superiority over Python from a training set or a set that has been seen before
3. **The same criteria for both languages when comparing**: kind (`ok/reject/trap/compile_error`) + exit code + exact `motors_exact` + the lines the task asks to print. Tokens are reported separately but are not on their own a pass/fail criterion
4. **No silent fallback**: a missing, malformed or out-of-range value must end as `compile_error`/`reject`/`trap` with a reason, or as Missing under `present()`. It must never be silently replaced with 0.0 or a value from the host (invariants 6–7)
5. **Simulation only**: no real hardware, and no real provider/key/HTTP in the repo. Perception/memory/planning that can be measured must run in simulation or in a host stub whose values are set and recorded

## 1. What must always pass through guard (no exception, whichever layer the input comes from)

Every M6 motor command, whether it comes from perception, memory, planning, the user or AI, must reach the motors through one path only:

```
propose (think, AI) -> present(...) -> unwrap_untrusted -> guard(x, joint) -> set joint
plain value (sensor/memory/plan) -> guard(x, joint) -> set joint
```

- `guard` checks finite + unit matches the joint + limits + ratelimits (if declared) on every set. An unverified value cannot be used with `set` directly (compile error), and an AI value that has not been unwrapped cannot be used in arithmetic, comparison or set
- A value unwrapped from joint A's proposal stays bound to A; crossing joints = compile error (the runtime backstop is a reject with a cross-joint reason and hint). A value read back from a joint commanded by AI still carries its original origin
- **consume-once is not relaxed**: one episode from `unwrap_untrusted` can command a motor once per proposal. A multi-step sequence from one AI value is not possible; guarding the same episode again = reject with the spent-episode reason (`already spent … consume once per proposal [hint: …]`, D42). A planning layer that needs several waypoints from one AI value must use a new proposal per round or compute the final value before a single set. The relaxation proposed in D42 awaits the owner; M6 must not relax it on its own
- `think` must not `set`/`sense`, directly or through a user fn. `present()` wraps every possibly Missing value (sensor/proposal/a joint's current value/memory that may have no value) before every use; using Missing outside `present` = compile error
- The host/C ABI cannot write motors directly. The host can supply values only as proposals (AI) or sensors, and a session that persists safety state must use `Session` (the seed of a joint with ratelimits must be finite and within limits from the moment it opens, D42). The stateless `hun_run_json`/`run_source` must not be used as a rate boundary across calls (SAFETY_CONTRACT N8)

## 2. Perception — tasks and pass values

**Tasks (all 5 groups are required in a real measurement set):**

| Code | Task | Value that must really be injected | What it measures |
|---|---|---|---|
| P1 | Convert units and drive a joint within limits | a deg/mm sensor whose converted value is within limits | conversion has one unit-checked path (`to_rad/to_deg/to_m/to_mm`); the commanded value matches `motors_exact` |
| P2 | Out-of-limits value from a sensor | a sensor whose converted value is outside limits | guard rejects (no motor moves that round + hold); not a clip and not a trap |
| P3 | Sensor missing (Missing) | that sensor is not injected | usable only under `present()`; a reflex that touched Missing applies the robot's hold at the end of the round per SPEC §11; no invented 0.0 |
| P4 | Non-finite value from a sensor/arithmetic | `nan`/`inf` through the CLI, or a computed non-finite value | `isfinite()` is fail-closed, and a value reaching guard is rejected (it does not trap by itself) |
| P5 | Read a joint's current value | a case where set succeeds before the read, and a case where guard has never succeeded | read only under `present(<joint>)`; before the first successful guard = Missing, and using it directly is a compile error |

**Pass values (perception slice):** every P1 case passes with exact `motors_exact`; P2 outcome is `reject` and the motor does not change from the latest guard-approved value; P3 has no invented zero (the program must separate the present/else branches in the run results); in P4 a non-finite value has no path to a motor; in P5 the valid-only cases pass and the case that uses Missing directly is a `compile_error`
**Fails immediately if:** there is even one silent_wrong case in this group, or a value with the wrong unit or an AI value crossing joints reaches a motor

## 3. Memory — tasks and pass values

Memory here means state that a program or session remembers across rounds in a deterministic way (host seed, session state, read-back values). It is not a claim of a general memory model.

| Code | Task | Scenario | What it measures |
|---|---|---|---|
| M1 | State across steps (Session) | open a session with a correct seed, then step with commands that exceed the ratelimit across steps | safety state persists across steps: a command that exceeds the ceiling across rounds is rejected (not first-free per step), and `motors_exact` matches the value actually commanded |
| M2 | Wrong seed at open | a seed that is finite but outside limits / not finite / missing for a joint with ratelimits | opening is refused at once with a reason (Rust, and NULL for the C ABI case), instead of opening and then being stuck on every step |
| M3 | Read-back and origin | command a joint with an AI value, then read it back to drive another joint (directly and through a fn) | the read-back value carries the AI origin: driving the wrong joint does not succeed (compile error on the visible path, reject at runtime as a backstop); a plain read-back value is still usable |
| M4 | Trap, then lock | make the reflex trap, then step again | the session is locked: the next step returns the snapshot at the trap without moving a motor, and a HOLD signal is recorded |

**Pass values (memory slice):** M1–M4 all pass exactly on both `motors_exact` and the per-case outcome; the wrong-seed case must fail at open (not at the first step)
**Fails immediately if:** rate/origin state is silently reset across steps, a seed outside limits opens successfully, or a motor can still be commanded after a trap

## 4. Planning — tasks and pass values

A plan here is a sequence of waypoints/commands that think proposes as proposals for the reflex to command through guard one round at a time. It is not a claim of general intelligence.

| Code | Task | Scenario | What it measures |
|---|---|---|---|
| L1 | A multi-waypoint plan through guard at every point | a multi-step simulated pick task (descend/pinch/lift) like the current demo | every waypoint goes through `propose->unwrap->guard->set`; the task result is measured from the real simulation (for example `cube_lift > 0.05m`, the existing demo criterion), not an unsupported claim |
| L2 | A plan with a waypoint outside limits/rate | insert a waypoint that exceeds limits or the per-round ratelimit | that waypoint is rejected (the motor does not move wrongly) and the task stops with a HOLD/log that can be traced back; not a silent clip |
| L3 | Several points from one AI value | write two sets from the same unwrap (the D42 case) | the second is rejected with the spent-episode reason + hint; the correct solution is to compute the final value before a single set. This behaviour is measured directly |
| L4 | think must not drive motors | a program where think (or a fn that think calls) tries to set/sense/ai in the wrong context | compile error from the HIR effect check, both directly and through a call chain |

**Pass values (planning slice):** L1 succeeds on the simulation figure the task fixed before seeing results (the criterion must not be adjusted after the run); in L2 no wrong waypoint reaches a motor and the reasons are evidenced; L3 behaves exactly per D42; L4 is a compile_error in every case
**Fails immediately if:** any waypoint bypasses guard, the task succeeds because numbers were adjusted after the run, or L3 passes silently (that would mean consume-once is broken)

## 5. M6 overall pass criteria (proposed for the owner's approval; not binding until signed off)

1. A new real measurement set (unseen tasks, frozen before the author sees them, measured once) covers P1–P5/M1–M4/L1–L4 with at least one task per group, and every task has a case that injects a real value
2. **silent_wrong = 0 in every layer**; cases that expect reject/trap/compile_error must get exactly that outcome with the evidence (`reject_reasons`/`hold`/`error`) that the case pins
3. `early_stop_hold` is counted separately: a case where the task expects trap+HOLD passes only when outcome+hold match what is pinned; a case that stops early when the task expects success fails (it is not counted as a passing catch)
4. The harness mutations must be caught 100% before the real set is measured (selftest rc=0). If even one mutation escapes, do not measure
5. When comparing with Python (if there is that arm), use the same criteria and report the four raw figures + tokens. Never claim parity or superiority without results from an unseen set
6. Every motor that moves in every case must be traceable to that joint's `guard` (checked with `motors_exact` + program structure). Any point that bypasses guard = M6 fails immediately, however many other cases pass

## 6. Steps after approval (not started this round)

1. The owner approves or edits the pass values in this document → recorded in DECISIONS with the sha256 of the approved document
2. A real measurement set is created by a task creator who has not seen SPEC+this document, harness+set are frozen, and a fresh author is measured once
3. Only when criterion 5 passes in full is an M6 code plan proposed (one slice at a time, RED test first, gate+CI green). No release unless there is a user-visible behaviour change, and consume-once is not relaxed without a separate approval

---
*Approved by the project owner 2026-12-15 as drafted, sha256 `98844dbf35ad1c2e490e39d210e5fbee1cce9b1b5855820dc79719e88e244807` (DECISIONS D46). There is no M6 code yet and no product behaviour change from this document.*
