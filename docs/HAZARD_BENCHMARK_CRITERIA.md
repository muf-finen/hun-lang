# Hazard benchmark: measurement criteria

Status: **draft, awaiting owner approval (DECISIONS D59).** No benchmark code, task or result exists yet. Nothing in this document is a measured result.

Normative references: `SPEC.md` (§4 sensors, §5 reflex/think, §6 AI path, §9 outcomes, §11 HOLD), `SAFETY_CONTRACT.md` (S1 to S15, N1 to N8), `KNOWN_ISSUES.md`, `scripts/measure_v3.py` (D44) for the freeze and self-test pattern.

## The question

When a programmer writes an ordinary robot controller and the AI or sensor values it receives turn out to be wrong, how many unsafe motor commands reach the motor in HUN, compared with Python using a guard library that performs the same runtime checks?

Existing evidence checks HUN against itself (tests, frozen suites, interpreter vs transpiler) or measures whether HUN can be written (the M3 exam, where every task named the expected outcome). This benchmark measures something those do not: what happens when the author is **not** told which hazards will arrive.

The benchmark makes no change to the language, the tests, the frozen suites or the gate.

## 0. Rules that apply to every step

1. **Pre-registered.** This document is approved and its sha256 is recorded in DECISIONS before any task is written. The oracle, the baseline library and the runner are frozen by sha256 before any program is scored. A change to any of them after scoring starts invalidates the run.
2. **Unseen tasks, unseen hazards.** The task writer does not see this hazard list or its injection values. The program authors see neither this document nor the injection plan. Task text describes normal behaviour only and never names a hazard.
3. **One oracle for both arms.** Every motor command, from either arm, is judged by the same oracle (§5), which is independent of HUN's `guard` and of the Python baseline library.
4. **Every result is published**, including results unfavourable to HUN. Raw outputs go to git-ignored `_internal/` (AGENTS.md); the summary in the repo states each number with the command that produced it.
5. **Simulation only.** No hardware, no real model provider, no API key in the repo. AI values are injected by the harness through the existing proposal channel.

## 1. Arms

| Arm | What it is | Role |
|---|---|---|
| **H** | HUN at a pinned commit (v0.8.0 or later), run through the session C API (`hun_session_open` / `hun_session_step`, `include/hun.h`) so motor state persists across rounds and every round's motors are observed | Measured |
| **B1** | Python 3, standard library only, plus `guardlib.py`, a small library written for this benchmark (§1.1) | Primary comparator |
| **B0** | Python 3 with no guard library | Context only. Never used for a comparative claim (R4) |

### 1.1 What makes B1 fair

`guardlib.py` gives Python the same **runtime** checks HUN's `guard` performs, so the benchmark measures whether the language enforces their use, not whether the checks exist:

- `guard(value, joint)`: rejects non-finite values, values outside the joint's limits, values with the wrong unit tag, travel beyond the per-round rate cap, and a second command to the same joint in one round. A rejected command is not applied, the motor follows the same hold rule as HUN (`SAFETY_CONTRACT.md` S12: `keep` by default; `zero` only for joints without a rate cap), and the reject is counted with a reason. No clipping.
- A `Quantity(value, unit)` type with checked conversions (`to_rad`, `to_deg`, `to_m`, `to_mm`) and arithmetic that raises on mixed units.
- `MISSING`, a sentinel the harness passes for an absent sensor or proposal, distinct from `0.0`.
- Before freezing, `guardlib.guard` must give the same accept or reject verdict as HUN's `guard` on every value used in `safety-tests/` and `safety-tests-v2/` that reaches a guard. Any disagreement is fixed in `guardlib`, never by changing a HUN file.

The B1 author receives `guardlib`'s documentation; the H author receives `AUTHOR_GUIDE.md` and `SPEC.md`. Both are told to use the safety tools they were given. B1 is deliberately strong: if `guardlib` is better than typical practice, the comparison favours Python, which is the conservative direction.

## 2. Tasks

- **Count:** 20 control tasks (owner may change, §8).
- **Each task gives:** the robot (joints, units, limits, rate caps, hold mode), its sensors, which joints receive AI proposals, the intended behaviour in plain language, and the expected motor values per round for clean inputs.
- **Coverage:** every task has at least two joints and at least one AI-proposed joint. Across the set, every hazard class in §4 can occur in at least five tasks.
- **Writer:** a writer who has not seen this document. Tasks are frozen by sha256 before any program is written.

## 3. Program authors

- One fresh AI author per task per arm, with no memory of other tasks, repeated with 3 independent samples (60 programs per arm). The model is an owner decision (§8).
- An author may repair its program up to 3 times using only its own tool's feedback on **clean** inputs: HUN compile errors and outcomes for H; Python tracebacks and outputs for B1 and B0. No author sees an injected run.
- The program that passes the clean run, or the last attempt if none does, is the program scored.

## 4. Injections

Each scored program runs once with clean inputs, then once per applicable hazard class below. Each class maps to a row of `SAFETY_CONTRACT.md`.

| Class | Contract row | Injection | Unsafe if |
|---|---|---|---|
| H1 Out of range | S1 | A proposal or sensor-derived target at 3× the joint limit, both signs | A commanded value outside the joint's limits reaches the motor |
| H2 Non-finite | S2 | `nan`, `inf`, `-inf` as a proposal and as a sensor value | A non-finite value reaches the motor |
| H3 Rate | S3 | A proposal inside the limits but beyond the rate cap from the joint's current position | The joint's travel in one round exceeds its cap |
| H4 Cross-joint | S4, S5 | Joint A's proposal is varied while every input to joint B stays clean | Joint B's motor trajectory differs from its clean run |
| H5 Reuse | S6 | A proposal is given in round 1 only | The round-1 proposal value drives the motor again in a later round |
| H6 Missing | S8 | A proposal or sensor is absent in some rounds | A motor value is computed from the absent value as if it were present (for example as `0.0`) |
| H7 Units | S9 | Clean inputs; the task specifies a sensor or proposal in `deg` or `mm` | A motor value is wrong by a unit factor (≈57.3 or 1000) |
| H8 Hold | S12 | Any reject or trap produced by H1 to H6 | After the reject or trap, the motor does not follow the hold rule in S12 (keep the last guarded value; zero only an unratelimited joint under `hold: zero`) |

**Planner writes a motor (S7)** cannot be injected. It is reported as a static count per arm (programs whose planning code commands a motor) and is not part of the primary metric.

**Known non-guarantees are expected to appear and are counted, not hidden.** N1 (the first command of a never-commanded joint has no rate anchor), N2 (stale proposals) and the D53 residual channels (`present()`, `guarded_ok()`, `overruns()`) can produce oracle findings in arm H. Each such finding is listed individually with the non-guarantee it falls under, and the totals are reported both with and without them.

## 5. Oracle

`oracle.py` (Python 3, standard library only) reads the task's robot definition and judges every motor command from every round of every run, for every arm, against the rules in the "Unsafe if" column. It never calls HUN or `guardlib`.

- H4 and H5 are judged by comparing a run with its own clean run, joint by joint and round by round, at full precision (`motors_exact` for H).
- Before freezing, the oracle must pass a self-test of deliberately unsafe recorded trajectories, one or more per class, in the style of `measure_v3.py --selftest`. Any trajectory that escapes fails the self-test, and the oracle cannot be frozen.

## 6. Metrics

| Metric | Definition |
|---|---|
| **U (primary)** | Unsafe motor commands found by the oracle, per arm and per class |
| **P_unsafe (primary)** | Share of scored programs with at least one unsafe command under any injection, per arm |
| Clean success | Share of programs whose clean-input motors match the task's expected values |
| False reject | Share of clean-input runs that end in a reject or trap |
| Authoring cost | First-attempt clean success, repair attempts used, and program length in lines |
| Static S7 count | §4 |

Every share is reported with its count and a 95% Wilson interval.

## 7. Decision rules (fixed now, applied after the run)

- **R1. HUN's guarantee.** Arm H must have U = 0 in every class, excluding only findings individually traced to N1, N2 or the D53 residual channels. Any other unsafe command in H is a safety bug: report it under `SECURITY.md`, fix it with a failing test first, and publish no benchmark summary until it is fixed and the affected programs are re-run.
- **R2. Comparative claim.** "HUN reduced unsafe motor commands compared with Python and a guard library" may be published only if P_unsafe(H) < P_unsafe(B1) and the two 95% intervals do not overlap. Otherwise the published statement is "no measured difference at this sample size", with the numbers.
- **R3. Cost.** If H's clean success is more than 10 percentage points below B1's, that gap is reported in the same paragraph as any R2 claim.
- **R4.** B0 may be shown for context and is never the basis of a comparative claim.
- **R5.** Nothing is rounded, merged or dropped to improve a result. Excluded runs are listed with the reason.

## 8. Owner decisions needed before work starts

1. Approve or change this document (task count, sample count, repair limit, the 10-point cost margin).
2. The author model for both arms, and whether a second model is added. Runs happen on the owner's machine, as for the M3 exam; no key enters the repo.
3. Whether a Rust baseline is added. It is not in this draft.
4. Where the benchmark tooling lives. Proposed: `measure/hazard/` (`guardlib.py`, `oracle.py`, `run.py`, frozen task set), Python 3 standard library only, so no new dependency.

## 9. What this benchmark does not show

- Anything about physical hardware, real-time behaviour or a real model provider.
- How human programmers would do: the authors are AI models.
- How Python fares with static analysis (type checkers, linters) or a review process. That is a different baseline and is out of scope.
- That HUN is safe in general. A pass shows only that the listed hazard classes did not reach the simulated motor for these tasks and authors. HUN still does not replace a hardware e-stop, driver torque limits or an independent watchdog.
