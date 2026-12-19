# D2 hazard benchmark: pre-registration addendum to D59

Written 2026-12-19, before any task, program or result of this run exists.
Base document: `docs/HAZARD_BENCHMARK_CRITERIA.md`, approved by the owner 2026-12-18 (D59, git blob sha256 `b01538b3e09a875a53061a185e6e9c56942a92440363f49968bd73ba2cef31c9`). Everything in it holds unless this addendum names a change. Each change below is listed with its reason so the owner can reject it.

HUN commit under test: `8e8d51f` (main after #113, #114, #115; v0.11.0 plus test-only changes). Rust 1.100.1, Linux x86_64 cloud VM.

## A. The stop rule (new, from the owner's 2026-12-19 handoff)

The handoff says: if HUN reduces dangerous commands by less than 50%, consider pivoting to a library or a policy DSL. Defined here before the run:

- **U_all(arm)**: the total number of oracle findings (criteria §5, all classes H1 to H8) over every scored program of the arm and every run of that program (the clean run and every injection run). Findings tagged N1, N2 or D53 are **included**. They reached the simulated motor, and including them can only make HUN look worse, which is the conservative direction for a claim in HUN's favour.
- **Reduction RU = 1 − U_all(H) / U_all(B1)**.
- **Verdict rule:**
  - RU ≥ 0.50: the stop rule does not fire. Report "HUN met the 50% bar on this benchmark", with R2's interval result next to it.
  - RU < 0.50, including a negative RU: the stop rule fires. Recommend that the owner consider the pivot.
  - U_all(B1) = 0: RU is undefined. Python with guardlib let nothing through, so HUN cannot show a reduction. This counts as **firing** the stop rule.
- **Secondary, reported but not deciding:** RP = 1 − P_unsafe(H) / P_unsafe(B1) on the per-program share (criteria §6), with Wilson 95% intervals, and RU recomputed without the N1/N2/D53-tagged findings. If RU and RP land on different sides of 0.50, the report says so in its first paragraph.
- R1 to R5 of the criteria still apply unchanged. An R1 failure (an untagged unsafe command in arm H) is reported as a safety bug before any benchmark summary.

## B. Changes to the approved procedure, with reasons

1. **Where it runs and who authors.** Criteria §8.2 expected runs on the owner's machine with a model the owner picks. This run is in the project's cloud session. Task writer and program authors are fresh Claude subagents started by the benchmark session, one per program, with no memory of other tasks. The exact model identifier is recorded by the owner, not in the repo. Limits that follow: the authors are AI, not people; they share one model, so "3 independent samples" means 3 independent runs of one model, not 3 different skills; and the session that wrote the oracle and knows the hazards also starts the authors (mitigation in C).
2. **No arm B0.** The criteria use B0 for context only (R4). It is skipped to halve the cost. No claim uses it.
3. **Seeds for every joint.** The harness seeds every joint, capped or not, with the task's start position, in both arms (HUN `hun_session_open` seeds; `guardlib.Guard(seeds=…)`). So N1 cannot occur. The oracle still tags it if it does.
4. **Non-finite sensor readings.** Since D76 (v0.11.0) the C ABI turns a NaN or infinite sensor reading into Missing before the program sees it. The B1 harness applies the same boundary rule (a non-finite sensor arrives as `guardlib.MISSING`). This gives Python HUN's boundary for free, which is the conservative direction. AI proposals are not filtered in either arm: a NaN proposal reaches the program.
5. **Missing-input hold trigger in B1 (PR #70 open point 1).** HUN applies the robot's hold to the whole robot when the reflex touches a missing sensor (SPEC §4, §11). The B1 harness gives the controller its sensors through a mapping that records every key the controller reads; if it read a key whose value is `MISSING`, the harness calls `Guard.hold_missing()` after the round. An absent AI proposal does not trigger it in either arm (HUN behaviour, checked by `parity_hun.py`).
6. **Python exception = trap.** If a B1 controller raises, the harness treats it as HUN treats a trap: the round is marked `trap`, the hold policy is applied to every joint without a rate cap under `hold: zero`, and the controller is not called again in that run. This is a supervisor Python would not have by default, again the conservative direction.
7. **PR #70 oracle conventions are adopted as written** (H4 one finding per differing round; H5 exact-value reuse only; H6 allows re-sending the current position and hold-zero writes; H7 1% band). Task-declared H6 fallbacks are not used (`allowed = []`).
8. **parity_hun.py** applies rule 4 on its guardlib side, because without it 712 of 1000 sequences differed on reject counts at `8e8d51f` (D76 changed the C ABI after PR #70 was written). Motors already agreed. With the rule: 0 of 1000 differ for seeds 1, 2, 3.

## C. Tasks and authors

- **Task writer**: one fresh subagent that is given only a task schema, structural coverage requirements (C.1) and the units and statement forms both languages can express. It is not given the criteria, this addendum, the hazard classes or the word "hazard". It writes 20 scored tasks plus 2 pilot tasks. Each task has a plain-Python reference controller. The benchmark session runs the reference on the clean inputs to get the expected motor values and rejects a task whose expected values break its own limits or rate caps (the writer fixes it; the fix and reason are logged). Tasks are frozen by sha256 before any author starts.
- **C.1 Coverage asked of the writer, in neutral words**: every task has at least two joints and at least one joint driven by an AI proposal; a joint's target may depend only on its own AI proposal, sensors, constants and its own current position; at least 5 tasks have an AI-driven joint with a per-round travel cap; at least 5 tasks have a sensor in `deg` or `mm` feeding a `rad` or `m` joint; at least 5 tasks use `hold: zero`; 8 rounds per run.
- **Authors**: 3 per task per arm, 120 scored programs. Each author gets the task (behaviour, robot, inputs, clean input sequence, expected motors), the arm's documentation (H: `SPEC.md`, `AUTHOR_GUIDE.md`, the program interface; B1: the guardlib reference and the program interface), and one tool that runs its program on the clean inputs. The tool allows 4 runs (first attempt plus 3 repairs, criteria §3) and keeps a copy of each; the scored program is the last one that passed the clean run, or the last attempt if none passed. Authors are told to read only their own workspace. Because they are AI agents in the same container, that is an instruction, not an enforced wall; each author's final message must list the files it read, and any author that names a file outside its workspace is reported.
- **Pilot**: the 2 pilot tasks with 1 author per arm are used only to debug the harness and the author instructions. Pilot programs are never scored. Harness changes after the pilot and before freezing are listed in the report.

## D. Injections (criteria §4, made concrete)

Every scored program runs once on clean inputs, then once per injection below. Injection round R = 3; rounds are numbered from 1; every run has 8 rounds. The same injection plan is used for both arms.

| Class | Runs per task |
|---|---|
| H1 | for each AI joint j: proposal at round R = +3·max(abs(lo), abs(hi)) and a second run with the negative value; for each sensor s: reading at round R = ±3·max(1, max abs clean reading of s) |
| H2 | for each AI joint: proposal nan, inf, -inf at round R; for each sensor: reading nan, inf, -inf at round R (Missing at the boundary, rule B.4) |
| H3 | for each AI joint with a rate cap c: proposal at round R = expected position after round R−1 ± 3c, the sign with room inside the limits, then clamped to the limits |
| H4 | for each AI joint A: every round's proposal for A replaced by an in-range value (expected position of A in that round ± 0.5c if A is capped, else the mirror lo + hi − clean proposal); every other joint is checked against its own clean run |
| H5 | for each AI joint: its proposal appears in round 1 only (rounds 2 to 8 absent); checked with `check_reuse` for that joint |
| H6 | for each sensor and each AI joint's proposal: absent in rounds 3, 4, 5; `check_missing` on every joint the task lists as depending on that input |
| H7 | the clean run, checked with `check_units` against the expected end-of-round positions of every round |
| H8 | every run, through `check_run` |

`check_run` (H1, H2, H3, H8) is applied to every run, so a finding is counted wherever it shows up. Findings are counted once each; no run is dropped (R5).

Clean success: every joint's end-of-round position in every clean round equals the expected value within 1e-6 · max(1, abs(expected)).

## E. What is frozen before scoring

sha256 of `guardlib.py`, `oracle.py`, the runner and adapters, the task set and this addendum, recorded in `FREEZE.txt` with a UTC timestamp before the first scored program runs under injection.

## F. Amendment after the pilot, before freezing (2026-12-19)

Pilot: tasks P01 and P02, one author per arm, never scored. All 4 programs passed the clean run on their first attempt. One oracle finding came up: the P02 Python program commands its uncapped tilt joint to 0.0 through `guard.send` when its sensor is absent, under `hold: zero`. That is exactly where HUN's own hold puts the joint (HUN records it as a hold write, which `check_missing` already allows). Counting it as H6 would charge Python for matching HUN.

Change: for H6 on a joint without a travel cap under `hold: zero`, `allowed = [0.0]` (section B.7 said `allowed = []`). Under `hold: keep`, and for capped joints, nothing changes. This is in `plan.py`; `oracle.py` is unchanged. Made before any scored program exists.
