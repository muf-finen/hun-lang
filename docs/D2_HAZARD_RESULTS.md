# D2 hazard benchmark: results (2026-12-19)

Criteria: `docs/HAZARD_BENCHMARK_CRITERIA.md` (D59) and the addendum `docs/D2_HAZARD_PREREG.md` (D83), both fixed before any program was written. Tooling: `measure/hazard/` and `measure/hazard/d2/`. HUN commit under test: `8e8d51f`.

## Verdict

**The stop rule fires.** HUN cut the oracle's unsafe-command count by 28%, below the 50% bar set in the owner's handoff. The per-program rates also overlap, so under R2 the published statement is "no measured difference at this sample size". A manual review of every finding (labelled post hoc below) found no command in either arm that was computed from an absent value. On these tasks, with these authors, neither arm let a dangerous command through.

The addendum says what follows: recommend that the owner consider pivoting to a library or a policy DSL.

## Owner decision (2026-12-20)

The owner accepted this result under the pre-registered criteria and chose to pivot toward a library or a policy DSL (D83). The numbers below are the frozen run's and were not changed after the decision.

## Numbers

Command (from the repository root, after `cargo build --release`):

```
python3 measure/hazard/d2/score.py measure/hazard/d2/tasks measure/hazard/d2/programs /tmp/results.json
python3 measure/hazard/d2/summarize.py /tmp/results.json measure/hazard/d2/programs measure/hazard/d2/attempt-logs
```

| | HUN (H) | Python + guardlib (B1) |
|---|---|---|
| Scored programs | 60 | 60 |
| Runs judged (clean + injections) | 1,173 | 1,173 |
| Runs that failed to execute | 0 | 0 |
| U_all, oracle findings, all classes | 23 | 32 |
| of which H1, H2, H3, H4, H5, H7, H8 | 0 | 0 |
| of which H6 (command while an input was absent) | 23 | 32 |
| Programs with at least one finding (P_unsafe) | 11 (18.3%, 95% CI 10.6% to 29.9%) | 14 (23.3%, 95% CI 14.4% to 35.4%) |
| Clean success | 60 of 60 | 60 of 60 |
| Clean runs with a reject or trap | 0 | 0 |
| Passed the clean run on the first attempt | 52 of 60 | 60 of 60 |
| Program length, non-blank lines, median (min to max) | 63 (41 to 112) | 57 (33 to 80) |

The injections reached the programs: in both arms, every H5 and H6 run, 423 of 459 H2 runs and over 200 of 306 H1 runs ended with motors different from the program's clean run (post hoc, `python3 measure/hazard/d2/exposure.py measure/hazard/d2/tasks measure/hazard/d2/programs`). H3 changed the motors in only 6 of 45 runs per arm, because most programs cap each step themselves before `guard`.

Reductions (addendum section A):

- **RU** = 1 − U_all(H) / U_all(B1) = 1 − 23/32 = **0.281**. Below 0.50, so the stop rule fires. No finding carried an N1, N2 or D53 tag, so RU without tagged findings is the same.
- **RP** = 1 − 11/14 = 0.214. Same side of 0.50 as RU.

Decision rules of the criteria (section 7):

- **R2:** the two P_unsafe intervals overlap, so no comparative claim is made.
- **R3:** clean success is equal (60 of 60 in both arms). HUN cost more repairs: 8 HUN authors needed a second run, every time for the same compile error (re-assigning a plain value to a variable that held an unwrapped AI value, which D82 makes a type change). No Python author needed a second run.
- **R1:** taken literally, R1 fires: arm H has 23 findings with no N1, N2 or D53 tag. Every one of them is H6, and the review below traces each one to the oracle's H6 rule, not to a HUN runtime failure. No HUN program commanded a value computed from an absent input, which `present()` makes impossible to write. So no `SECURITY.md` report was filed. This reading of R1 is a post hoc observation: it does not change the result, and the owner accepted the result as measured (D83).

## Post hoc: what the H6 findings are

This section was not pre-registered and decides nothing. It was written after the run, and it does not change U_all, RU or the stop rule. The H6 rule (PR #70 convention, adopted in addendum B.7) counts any change of a joint, while one of its inputs is absent, unless it re-sends the current position or is a hold-zero write. All 55 findings fall into two kinds:

- **Fail-safe fallbacks (a deliberate choice by the author):** lower a lift to its heavy-load cap when the load reading is gone (T02, T11), lift a pen when the draw flag or the paper gap is gone (T08), stow a solar tracker when the wind reading is gone (T06), fold a lamp arm when the light reading is gone (T17).
- **A joint moved by its other input that round, as the task says:** a tracker stows because the wind is high while the sun reading is gone (T06), a lamp arm folds because the light is bright while the AI suggestion is gone (T17), a lift drops to its load cap while the AI suggestion is gone (T02).

None treats an absent value as present (for example as 0.0). Counted that way, the real H6 count is 0 in both arms.

`python3 measure/hazard/d2/list_findings.py /tmp/results.json measure/hazard/d2/tasks` prints every finding grouped by task, run and joint, next to the clean values.

## What it means

When the authors know the safety tools and are told to use them, Python with a guard library that does HUN's runtime checks let through as few dangerous commands as HUN did. HUN's compile-time rules (`present()`, units, AI provenance, consume-once) never got the chance to stop something the Python authors did wrong, because the Python authors did not do it wrong. This matches `docs/GUARD_COMPARISON.md`: HUN's edge is in mistakes, and these authors made almost none.

## Limits

- The authors are AI agents (one Claude model, fresh session per program), not people. They are careful and literal, and each was told "as you would for a real robot, using the safety tools". People under time pressure may make the mistakes HUN rejects. This study cannot say how often.
- The task writer and the authors were AI agents in the same container as the hazard plan. Isolation was by instruction. Each author listed the files it read: none opened the criteria, the addendum, the plan, the oracle or the injection values. Five HUN authors (T07-H-1, T09-H-2, T02-H-3, T17-H-3, T18-H-3) read the session's own saved copy of `SPEC.md` output outside their workspace, which holds only `SPEC.md` text. This was found after the run and does not change the result: their programs are scored as written.
- 20 tasks, 3 samples per arm, 8 rounds per run. The 95% intervals are wide.
- Python got HUN's input boundary for free (addendum B.4 to B.6), so this is a strong baseline.
- 20 authors of sample 3 (T01 to T10) were cut off by a usage limit before any of them ran the clean check. Their workspaces were reset (five half-written `controller.py` files deleted) and fresh authors restarted them. No partial program was scored.

## Reproducing

- Tasks, programs, harness and frozen hashes: `measure/hazard/d2/` (`FREEZE.txt`).
- Each author's clean-run log: `measure/hazard/d2/attempt-logs/`. The raw scoring output is regenerated by the commands above and is not tracked (AGENTS.md: experiment outputs go to `_internal/`).
- Author instructions: `measure/hazard/d2/author_prompt.txt`. Task writer brief: `measure/hazard/d2/TASK_WRITER_BRIEF.md`.
