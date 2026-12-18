# Competitive benchmark plan

The external review's central technical question is fair: is HUN better than a guard a team would write themselves in Rust or Python? Nothing in v0.9.0 answers it. This document plans how to answer it with evidence, building on what the project already approved. It is a plan; no benchmark in it has been run, and no number in it is a result.

Labels follow [AUDIT_V0.9.0.md](AUDIT_V0.9.0.md).

## 1. What already exists (Verified)

- **D59** (owner-approved 2026-12-18, `DECISIONS.md:587`) pre-registers a hazard benchmark in `docs/HAZARD_BENCHMARK_CRITERIA.md` (approved blob sha256 `b01538b3…`): 20 tasks written by someone who has not seen the hazard list, 3 independent AI authors per task per arm, 8 hazard classes mapped to SAFETY_CONTRACT rows, one oracle independent of both arms, decision rules R1 to R5 set before any run, every result published.
- Arms in D59: H (HUN through the session C ABI), B1 (Python stdlib plus `guardlib.py`, which performs every check HUN's `guard` does), B0 (plain Python, context only).
- D59 §8 as approved: **no Rust baseline**. The author model is still open and is the owner's choice (`DECISIONS.md:595`).
- Draft PR #70 holds `guardlib.py`, the oracle and a parity check of `guardlib` against HUN's `guard`. It is not merged.
- Issue #53 asks for correctness, latency, memory, lines of code and bugs caught against hand-written Python and Rust guards. v0.9.0's `docs/BENCHMARKS.md` covers timing only.
- `docs/HAZARD_BENCHMARK_CRITERIA.md:3` still says "draft, awaiting owner approval". D59 records that this line stays as it is in the approved blob, so it is correct by that rule, but it confuses readers. A note at the top of the file would need a new sha256 and D-entry; a pointer from README is cheaper.

## 2. The questions, in order

1. **Safety outcome.** When authors do not know which bad inputs will arrive, how many unsafe motor commands reach the motor with HUN compared with a hand-written guard? (D59's question, extended to Rust.)
2. **Cost to the author.** Lines of code, revisions to a clean pass, and commands wrongly rejected on clean inputs.
3. **Runtime cost.** Per-step latency (p50, p99, max) and memory over a long run, for HUN in process, HUN through the ROS 2 bridge, and a hand-written guard node doing the same checks.
4. **Integration cost.** Steps and dependencies to put each option between a planner and a `ros2_control` controller.

Question 1 decides whether HUN's language adds safety. Questions 2 to 4 decide whether the added safety is worth adopting.

## 3. Arms

| Arm | What it is | Status |
|---|---|---|
| H | HUN at a pinned release, session C ABI (and, for question 3, the bridge) | In D59 |
| B1 | Python plus `guardlib.py` | In D59; tooling in PR #70 |
| B2 | Rust std-only, with a small `guardlib` crate giving the same runtime checks as B1 (finite, limits, unit tag, per-round travel, one command per joint per round, hold rule) | **New. Needs a D-entry and the owner's approval**, because D59 §8 says no Rust baseline and the approved document is pinned by sha256 |
| B0 | Plain Python, no library | Context only, as in D59 |

Recommendation: add B2 through a separate D-entry that reuses D59's tasks, oracle, hazard classes and decision rules unchanged, so the approved document is not edited. The review asked for exactly this comparison, and an evaluator will ask for it too.

## 4. Metrics and how each is measured

| Metric | Measured by | Source of truth |
|---|---|---|
| U: unsafe commands reaching the motor, per hazard class | D59 runner and oracle | `oracle.py` (PR #70), independent of HUN's `guard` |
| False rejects on clean inputs | Same runner, clean run | Oracle plus the task's expected values |
| Lines of code | `tokei` or a line count excluding comments and blanks, per scored program | Scored program files |
| Author revisions | Runner log | Runner log |
| Step latency p50/p99/max | Extend `scripts/bench.py`; for the bridge reuse `docs/audit/probes/bridge_probe.py` | Script output, with machine and load stated |
| Memory over 1,000,000 steps | Extend `docs/audit/probes/bridge_mem.py` to each arm | `/proc/<pid>/status` VmRSS and VmHWM |
| Integration steps | A written checklist per arm, followed on a clean container | The checklist and the container log |

Every number goes into the results file with the command that produced it (AGENTS.md evidence rules). Raw outputs go to `_internal/`.

## 5. Decision rules (set before running)

D59's R1 to R5 apply to all arms. Added for B2 and for the runtime questions:

- A "HUN is safer than B2" claim needs the same 95% interval test as R2.
- If B2 reaches U = 0 at a similar author cost, the report says so plainly. HUN's case then rests on runtime properties (policy as a separate checked file, one audited path to the motor, the audit log) rather than on the language catching author mistakes. That would change [PRODUCT_STRATEGY.md](PRODUCT_STRATEGY.md), and the project should know it before any partner does.
- A latency comparison is reported only from one machine, one load condition, the same build profile, and with tails.

## 6. Outside tools to compare against (Unverified until checked)

These are candidates an evaluator will name. This audit has not checked what each one enforces, so nothing here is a claim about them.

- `ros2_control`'s joint limits handling, and whatever limit enforcement its controllers provide.
- MoveIt's trajectory checks and time parameterization.
- A plain ROS 2 node with hand-written limit, rate and freshness checks (in effect B2 as a node).
- LLM guardrail frameworks. These mostly filter text, not motor values, so they are probably not comparable; confirm before saying so in public.

Recommendation: write one page per tool, from its documentation and source, stating which of the 8 hazard classes it covers, before any public comparison mentions it.

## 7. Order of work

1. Finish and review PR #70 (`guardlib`, oracle, parity) against v0.9.0. No owner decision needed beyond merging.
2. Ask the owner for: the author model (D59 §8, still open), whether to add B2, and whether a hosted model may be used (spending). See [ROADMAP_V0.10.0.md](ROADMAP_V0.10.0.md).
3. Write the B2 `guardlib` crate and its parity test against HUN's `guard`, mirroring PR #70.
4. Commission the 20 tasks from a writer who has not seen the hazard list (D59 §2). Who writes them is the owner's call.
5. Run, score, publish everything, including results unfavourable to HUN.
6. In parallel, the runtime benchmark (question 3), which needs no authors and can run now.

## 8. What would make this benchmark invalid

- Changing the oracle, `guardlib`, the tasks or the runner after scoring starts.
- Letting a program author see the hazard list or an injected run.
- Comparing HUN's tuned path against an unoptimised baseline build.
- Reporting medians without tails, or one run without the machine's load.
