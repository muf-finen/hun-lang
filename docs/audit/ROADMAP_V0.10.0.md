# Proposed roadmap for v0.10.0

A proposed order of work after the v0.9.0 audit. **None of it has started.** Phase 2 waits for the owner to approve the priorities. Items marked "owner" need the owner's decision under AGENTS.md or the project instructions (behaviour changes, releases, spending, outside contact, hardware).

IDs refer to [AUDIT_V0.9.0.md](AUDIT_V0.9.0.md) (F), [SAFETY_GAP_REGISTER.md](SAFETY_GAP_REGISTER.md) (H) and [TECHNICAL_GAP_ANALYSIS.md](TECHNICAL_GAP_ANALYSIS.md) (T). Sizes are rough guesses (S under a day, M a few days, L a week or more) and are Unverified.

## Principles

- Evidence before features. No new language syntax unless a safety gap needs it, and then only through a D-entry.
- Fix what would mislead an outside evaluator first.
- Every behaviour change gets a D-entry, frozen tests that fail before the fix, and the owner's approval.
- Do not release to show progress. Release when a user would notice a change and the docs match it.

## P0: make what is published true (no behaviour change)

| ID | Work | Size | Owner? |
|---|---|---|---|
| P0-1 | One docs-sync PR: README (version, 140 tests, Safety API, ROS 2), website `docs/index.html`, ROADMAP status, SAFETY_CONTRACT (version heading, D61 rows, Linux verify commands, a row stating that rate caps are per round), KNOWN_ISSUES header, DECISIONS index, BENCHMARKS label, the `hold_evidence` doc comment in `src/safety.rs`, and a "what must sit below HUN" section in the ROS 2 README covering H-10 and H-12 | M | No |
| P0-2 | Docs consistency check in the gate (T-1): version strings, newest CHANGELOG heading, README test count | S | No |
| P0-3 | Draft D-entries, with failing tests attached, for the three design changes: time-based rate cap (H-1, T-2), bounded proposal record (H-2, T-3), per-joint outcome in `StepReport` (H-3, T-9) | M | Owner approves each D-entry |
| P0-4 | Issue and PR hygiene: close #55 and #56 as delivered (links to #74, #73); note on #53 that the comparison part is still open | S | Owner for closing #47 and #43, and for deleting the stray `0.9.0` tag |

## P1: fix the high gaps and test against something other than HUN

| ID | Work | Size | Owner? |
|---|---|---|---|
| P1-1 | Bounded proposal record (H-2); long-run memory test flat over 1,000,000 steps | M | After P0-3 approval |
| P1-2 | Time-based rate cap (H-1); frozen tests for fast host loops | M | After P0-3 approval |
| P1-3 | Per-joint outcome in `StepReport` and the bridge reply (H-3) | S | After P0-3 approval |
| P1-4 | Move freshness and proposal identity into the bridge; read deadline and restart in the Python client (H-4, H-5, H-6, T-5) | M | Protocol D-entry |
| P1-5 | Fault injection for `SafetyController` and the bridge (T-4, H-15) | M | No |
| P1-6 | Tracking check in `arm3.hun` and an AUTHOR_GUIDE pattern (H-7, H-8) | S | No |
| P1-7 | Finish PR #70 (D59 tooling); add a Rust arm B2 if approved; run D59 and publish every result ([COMPETITIVE_BENCHMARK_PLAN.md](COMPETITIVE_BENCHMARK_PLAN.md)) | L | Owner: B2, author model, task writer |
| P1-8 | Add the typed API and the bridge to `scripts/bench.py`, tails included (T-11) | S | No |
| P1-9 | Property tests against a small independent reference model of the guard rules; adversarial cases from #54 (T-8) | M | No |

## P2: real integrations, still in simulation

| ID | Work | Size | Owner? |
|---|---|---|---|
| P2-1 | Real ROS 2 (Humble, then Jazzy) job in CI with a `ros2_control` mock arm (T-6) | M | No (free for a public repo) |
| P2-2 | Local model through `AiProvider`, recording how often HUN rejects real model output (T-7, #57) | M | Owner for any hosted model or key |
| P2-3 | Append-only audit log in the bridge (T-12, #58) | M | No |
| P2-4 | Distribution: record or lower MSRV with a CI proof, add the bridge to release assets (T-10) | S | Owner for crates.io publishing |
| P2-5 | Refuse `ai:` sensor keys at the API and bridge (H-13); correct the `HOLD(zero)` log text (H-16) | S | D-entry for H-13 |

Hardware-in-the-loop, which the external review places here, is left out. AGENTS.md says "Never: real robot hardware (simulation only)", and hardware operations need the owner's approval. It comes back only if the owner changes that rule.

## P3: make HUN easy to evaluate

| ID | Work | Size | Owner? |
|---|---|---|---|
| P3-1 | Evaluation kit: one container, the ROS 2 demo, the reject log, a guide to editing the policy (#61) | M | No |
| P3-2 | One-page brief and an interview script ([PRODUCT_STRATEGY.md](PRODUCT_STRATEGY.md) section 5) | S | Owner uses them |
| P3-3 | Move the Android and cognitive-architecture docs out of the main `docs/` folder | S | Owner |

Owner-only and not scheduled here: interviews, design partners, pilots, pricing, licence changes, public posts and announcements.

## Release criteria for v0.10.0

Proposed. The owner decides whether and when to release.

1. P0 complete, and P1-1 to P1-4 merged with their D-entries.
2. Gate and every CI job green; the docs consistency check passes.
3. SAFETY_CONTRACT and README describe exactly what ships, including remaining limits.
4. Benchmarks rerun on the release commit and labelled with its version.
5. Release notes written in advance and checked against the assets, per RELEASING.md.

v0.10.0 is the right number if P1-3 changes `Verdict` or `StepReport` in a way hosts can see, because the project is pre-1.0 and bumps MINOR for breaking changes.

## Decisions needed from the owner before Phase 2

1. Approve the P0 then P1 order, or change it.
2. Approve drafting D-entries for H-1, H-2 and H-3 (drafts only; each comes back for a separate yes).
3. D59: add the Rust arm B2? Which author model? Who writes the 20 tasks?
4. Where audit documents live. AGENTS.md says audits go to `_internal/`; this PR puts them in `docs/audit/` because the brief asked for a docs PR. Keep, move, or keep only the roadmap public.
5. Repo housekeeping: close #47 and #43, and delete the stray `0.9.0` tag.
