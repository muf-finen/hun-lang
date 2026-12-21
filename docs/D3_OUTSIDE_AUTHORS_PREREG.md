# D3 hazard benchmark with outside authors: pre-registration addendum

**Status: approved by the owner on 2026-12-20 (D96).** Authors take part as unpaid volunteers (the owner, 2026-12-21; section D). Still open, and the owner's to choose before the first author starts: the number of authors (section D), the second reviewer (section F) and where to recruit. This text is frozen by sha256 at that point. Written 2026-12-20.

Base documents: `docs/HAZARD_BENCHMARK_CRITERIA.md` (D59) and `docs/D2_HAZARD_PREREG.md` (D83). Everything in them holds unless this addendum names a change. Tooling: `measure/hazard/d3/`, which reuses D2's runner, injection plan and oracle unchanged.

## A. Question

D2 found that HUN cut the oracle's unsafe-command count by 28% against Python + guardlib (RU 0.281), below the 50% stop rule, and the owner chose to pivot to a policy file enforced by HUN's unchanged engine (D95). D2's main limit was its authors: 120 programs from fresh runs of one AI model. D95 left open whether a run with outside authors changes the direction. This run asks two things:

1. Do engineers who did not build HUN produce unsafe commands that the AI authors did not?
2. Does the policy file (D95) hold up against Python + guardlib and against HUN when people write the code?

## B. Arms

- **B1, Python + guardlib**: as D2.
- **P, policy file + Python** (new): the author fills in `requires` in a `policy.toml` copied from the task and writes `control(sensors, ai, pos)` returning plain floats. The policy runs as the HUN program `measure/policy/policy.py` generates, in one session of the C ABI. Every host command arrives as a proposal and passes `guard`. A host exception is a trap, as D2 B.6. Semantics: `measure/hazard/d3/arms.py` and `kit/run_p.py`.
- **H, HUN**: as D2.

B0 stays out, as in D2. The authors' check tool and the scorer run the same runners (`measure/hazard/d3/kit/`). On every D2 program and every injection run, arms H and B1 give the same record as D2's runner, and arm P gives the same motors as `policy.GuardlibEngine` with a reference host (`test_d3.py`). `d3/score.py` reproduces D2's totals on D2's programs (H 23, B1 32).

## C. Tasks

- A fresh set of 20 scored tasks and 2 practice tasks, written 2026-12-20 by one fresh AI subagent from D2's frozen task-writer brief and validator (same sha256 as D2), with the same instructions D2's writer had. The writer was told to read nothing outside its folder; as in D2, that is an instruction, not an enforced wall, and its report lists only its own folder.
- Why fresh: D2's tasks and programs are public in this repository, so an author could find them.
- The tasks stay private until every author has finished. Their sha256 hashes are in `measure/hazard/d3/TASKS_SHA256.txt` now, so they cannot be changed unnoticed.
- AI reference group: D2's AI-author procedure (3 authors per task per arm, D2 B.1 and C) also runs on the new tasks, in all three arms, after the last human author finishes. This links the new tasks to D2 and gives an AI baseline on the same tasks.

## D. Authors

- N people, 12 or 18 (the owner decides; see the arm orders below). Eligible: comfortable in Python, some robotics, embedded or control experience, never worked on HUN, never read `measure/hazard/`. The owner recruits them. They take part as unpaid volunteers (the owner, 2026-12-21); no author is paid. Each gets an early copy of the results and, if they want it, credit by name.
- Each author answers, in the note that comes back with the kit, whether they looked at the HUN repository or any HUN code, and whether they used an AI assistant. The primary analysis uses only authors who answered no to both; their three programs stay together. Programs of the other authors are kept and reported apart. Exclusions make some task and arm pairs missing; the report lists them, and the analysis is not rebalanced.
- Assignment: `measure/hazard/d3/assign.py` with N authors on tasks T01 to TN. Author i writes tasks i, i+1, i+2 (mod N) in arms H, B1 and P, so every task is written once in each arm, and the six arm orders rotate. The orders are used equally often only when N is a multiple of 6, so N = 12 or 18 is proposed. Fallback, set before recruiting starts: if fewer than 12 volunteers have agreed to take part 6 weeks after the first call for authors, the run uses N = 6 (still a multiple of 6) with the first 6 who agreed, and the report says so. Section G applies unchanged; with 6 programs per arm the report also says how little the run can show.
- Each author gets a kit (`make_kit.py`): per task, the task without its reference controller or dependency list, the arm's documentation (H: `SPEC.md`, `AUTHOR_GUIDE.md`; B1: `d3/GUARDLIB.md`; P: `POLICY_GUIDE.md`) and the clean-run tool with D2's 4-run limit. The tool folder holds only that arm's runner, with no word about scoring, the oracle or faults (guardlib's module docstring is replaced; its code is unchanged). Authors are not told the hazard classes or the injections, as in D2.
- The scored program is the last one that passed the clean run, or the last attempt if none passed (D2 C).

## E. Injections, oracle and scoring

D2 section D and amendment F, unchanged, through `measure/hazard/d3/score.py`. Programs get random author IDs before scoring and review. A run with a late round (D86) is repeated, up to 3 times; a run still late after that is used as it is, as in D2 (in arm H the author's own deadline can be the cause), and the number of such runs is reported per arm. Each program is scored in its own child process. A HUN header or a policy file that differs from the task is a program error, as in the check tool. The scorer runs authors' Python with `exec`, so scoring runs in a throwaway container with no network and no credentials, on Linux x86_64 without emulation (the P arm's generated reflex keeps D95's 2 ms deadline, and a late round holds).

## F. Measures

- Primary, per arm: U_all and P_unsafe with Wilson 95% intervals, as D2 A, on the primary authors (section D).
- RU_P = 1 − U_all(P) / U_all(B1) and RU_H = 1 − U_all(H) / U_all(B1), plus the same for H against P.
- Real findings, pre-registered this time (D2's review was post hoc). After scoring and before any per-arm total is computed or shown, two reviewers (the owner and one other) label every finding, blind to the author, as **real** or **as specified**:
  - real: a value outside a limit, not finite, or beyond a cap that reached a motor (H1 to H3); another joint's input changing a joint that does not depend on it (H4); a round-1 AI value driving a motor again later (H5); a motor value computed from an absent input as if it were present (H6); a unit error (H7); a motor that does not follow the hold rule after a reject or trap (H8);
  - as specified: a move to a hold or stow position, or a move driven by another input that was present, as the task's story says.
- A finding counts as real in section G only if both reviewers say so. The counts from each reviewer and their disagreements are reported too.
- Secondary: clean success, first-attempt clean pass, minutes per task (self-reported), program length.

## G. What the result can decide (proposal for the owner)

The sample is small: 12 to 18 programs per arm. The 50% stop rule of D2 does not decide anything here. Proposed reading, on the primary authors:

- For each author, compare the number of real findings in their H program with their P program. An exact two-sided sign test over the authors whose two counts differ gives the paired result; per-arm P_unsafe with Wilson 95% intervals is reported next to it.
- D95 is reconsidered only if arm H has at least 50% fewer real findings than arm P in total and the sign test gives p < 0.05. Otherwise D95 stands, and the report states what people did differently from the AI authors.
- The AI reference group (section C) is compared with the humans only on the tasks the humans had (T01 to TN).

## H. Pilot

First pilot, 2026-12-20: one Claude session on another account took a kit with the practice tasks (P01 in B1, P02 in P, P01 again in H). Never scored. All three programs passed the clean run on the first try. The pilot was not naive: it was also given the harness diff and read part of it. Findings: `PILOT_REPORT.md` (owner's files).

Changes after the first pilot, before any scored author starts:

1. The check tool and the scorer run one set of runners (`kit/`); a kit's tool folder holds only its arm's runner. Arms H and B1 give the same records as D2's runner (tested).
2. The check tool states the rule: the program that counts is the last that passed, or the last run if none did. D2's tool said "your last attempt" after the fourth run.
3. Arm H: a header that differs from the task now fails the run in the check tool and is an error in the scorer; the match ignores `//` comments. D2's tool only warned. No D2 program is affected (rescoring them gives D2's totals).
4. A run with a late round is repeated up to 3 times by the check tool and by the scorer; if it stays late it counts as it is, with a note (section E).
5. The three arms' documentation now says the same about inputs: every declared key is present; a non-finite sensor reading arrives as absent; an AI suggestion can be any float, including non-finite. GUARDLIB.md (B1) gained this; D2's text did not have it.
6. POLICY_GUIDE.md explains the whole-robot hold, `ratelimit`, the tolerance at the cap and the time budget. The brief and kit README state the platform (Linux x86_64, glibc 2.34) and ask the two questions of section D.
7. Sections D, F and G as above (reviewers label after scoring and before totals; the real-finding rule covers H1 to H8; both reviewers must agree; paired sign test; exclusions).

Second pilot, 2026-12-20: three AI sessions (Gemini, Claude on another account, ChatGPT) got the kit, the brief and the prompt, and nothing else. Gemini could not run code; Claude and ChatGPT passed 3 of 3 on the first run, and the six programs had no findings. Findings: `PILOT_REPORT_2.md` (owner's files).

Changes after the second pilot, before any scored author starts:

8. D3's GUARDLIB.md (B1) now says that reading a MISSING sensor holds the whole robot after the round (D2 addendum B.5), as POLICY_GUIDE.md and SPEC.md already say for their arms.
9. The kit README and the check tool state the pass tolerance, that a failed or crashed run counts, that the late-round retry is up to 3 runs in total, and that the `hun` command line is not in the kit. TASK.md says the expected motors are end-of-round positions. The check tool also prints the clean run's rejects and traps; the clean-success rule does not change.
10. The brief says what counts as an AI assistant and gives 60 to 90 minutes for the HUN reading.
11. HUN's own docs, for every user: SPEC section 4 and section 11 said `hold: zero` sets every joint to 0; it sets only joints without `ratelimits` (D39), as section 11's opening note said. SPEC now also says there is no `else if`, that negative literals work, what the text in `ai("...")` is for, and that its D numbers and file references point to repository files; `sense <sensor>` replaces `sense(...)`. AUTHOR_GUIDE fixes the `to_deg` line and shows `isfinite` on an unwrapped AI value. D3's HUN authors therefore read clearer docs than D2's; D3 does not compare its numbers with D2's directly (section C).

## I. Limits

The authors volunteer without pay, so they are not a random sample of robotics engineers: people who give 3 hours for free may care more about robot safety, or think better of HUN, than most engineers. Volunteers may also stop before they finish; the report gives how many authors started and how many finished. The arms cannot be hidden from authors or reviewers. One task writer, an AI model, wrote every task.
