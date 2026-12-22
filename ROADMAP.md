# HUN roadmap

Updated 2026-12-22 (v0.13.0). This file is the only place that sets the work order.
Do not skip a milestone that has not met its exit criteria. The order may change when the reason is recorded in `DECISIONS.md`.

[Current status](#current-status) · [Next](#next-ordered-by-risk) · [Milestones](#milestones) · [Proposal appendix](#proposal-appendix-cognitive-stage-ah-mapping-table-not-a-parallel-work-order) · [All documents](docs/README.md)

## Current status

**v0.13.0 (2026-12-21)** ships the policy file's product form, `hun-interp policy check` and `policy compile` (D97, chosen by the owner 2026-12-21), a Rust port of the prototype in `measure/policy/` that writes the same bytes. It also ships `docs/QUICKSTART.md` with Python and C++ examples (#59, #60) and the pre-registration and tooling of the D3 hazard benchmark with outside authors (D96), who take part as unpaid volunteers. The language, the engine and the C ABI do not change. The policy file adds deployment properties, not measured extra safety (D95). Open at release: A-15 and A-17, fixed on main for the next release (D98, D99). Growing the language stays paused; M6 has no code.

<details>
<summary>Status at earlier releases (v0.12.0, v0.11.0, v0.10.0)</summary>

**Status at v0.12.0 (2026-12-20):** v0.12.0 ships the fixes from the two audits of v0.11.0, each approved by the owner: D84 (finite limits), D85 (strict host inputs), D86 (a late reflex round in a `Session` releases none of its commands), D87 to D93 and D94 (`--compile` traps on the 10-overrun streak), with H-07, H-08, H-11, H-12, H-15, H-17 and H-19. The D2 run of the hazard benchmark (D83, PR #116) cut dangerous commands by 28% against Python + guardlib (RU 0.281), below the owner's 50% stop rule; the owner accepted the result and chose to pivot toward a library or a policy DSL. The pivot's first form is a policy file enforced by HUN's unchanged engine (D95); its product form is a CLI command, `hun-interp policy check` and `policy compile` (D97, chosen by the owner 2026-12-21, released in v0.13.0), ported from the prototype in `measure/policy/`. The D2 authors were AI models only (120 programs), so the next benchmark needs outside engineers as authors. Open from the 2026-12-19 audit: A-15 and A-17 (`KNOWN_ISSUES.md`). Growing the language stays paused; M6 has no code.

**Status at v0.11.0 (2026-12-19):** v0.11.0 closes every critical and high finding of the 2026-12-19 audit (D77 to D82, each approved by the owner) and ships the work from issues #53, #54 and #58 (D72 to D76). Open from that audit: A-15, A-16, A-17 and the repo and website work (`KNOWN_ISSUES.md`). M6 has no code.

**Status at v0.10.0 (2026-12-18):** the owner chose "integration first" on 2026-12-18 (D61). Growing the language is paused. v0.10.0 closes the P0 list from the independent audit of v0.9.0 (PR #77) and the three changes it led to, each approved by the owner: `min_period:` so HUN times session steps itself (D67), a bounded record of spent AI values (D68) and a per-joint outcome in `StepReport` (D69). It also fixes an S5 bug found in review, where an AI value could drive another joint after a second `guard`. M6 has no code and stays paused.

The earlier status paragraph (v0.6.2) is in the git history of this file.

</details>

## Next (ordered by risk)

1. ~~**`hold: zero` does not work** (KNOWN_ISSUES K-01)~~ Closed 2026-12-13: a reject sets that joint to 0, a trap sets every joint to 0 (`hold: keep` keeps the old value), with tests covering reject+trap. The rest is closed too: a Missing sensor that the reflex touched in a round applies the robot's `hold` after the reflex ends (the per-event table in SPEC §11 + test `hold_applies_on_missing_sensor_touched_in_reflex`); a single overrun does not change the motors by itself (it ends in a trap only after 10 consecutive rounds)
2. **The "AI writes HUN" measurement ground**, measured with the same criteria three times: B91 (HUN 11/9/10) → B93 (19/17/18) → B94 after adding plain-run documentation to SPEC §5/§10 (HUN **19/19/19**, injection 12/12, Python 20/20×3 in B91; see `_internal/baseline-hun-b94-r1/SCORECARD.md`). **The 19/19/19 score is on the `tasks/open` training set, which the author has seen many times. It is not an exam result on unseen tasks.**
   Real exams on new tasks (SPEC sha256 locked before the tasks were created, the task creator did not see SPEC, a fresh author ran once, the same kind+rc+token criteria for both languages; raw results in `_internal/exam/`): set 1 (SPEC d677b35c) HUN 17/20 vs Python 20/20 → language fix D27; set 2 (SPEC ec354317) HUN 18/20 vs Python 20/20 → run-level outcome clarified, D28; set 3 (SPEC 63720d2f) HUN 18/20 vs Python 19/20 → added m/s2, rad/s2 + the overrun recipe, D29; **set 4 (SPEC 107bb2d2) HUN 20/20 = Python 20/20: not worse than Python on unseen tasks, M3 criterion passed** (two exam procedure errors along the way are recorded as they happened: the Python arm of set 2 was damaged by indentation while sending JSON, so it was rerun cleanly on its own; in the first run of set 4 the expected file used the wrong key, so the checker compared tokens with empty values; the checker was fixed to accept both keys and the original program files were scored without editing them)
3. ~~**AI values cannot be multiplied or divided** (K-02)~~ Decided (D24): scaling by a dimensionless factor is allowed and keeps the origin. Done 2026-12-13
4. ~~**A real `ai()` provider**, through the proposal slot only~~ Connected (D25): the `AiProvider` trait + `run_source_with_provider`. The host plugs in its own responder, values still pass `guard` as before, and there is no key/HTTP in the repo (2026-12-13)

### Whole-system review 2026-12-18 (Claude): items 5–8 merged into main
Baseline: main 231f961 (v0.7.0) passed the full gate on Linux (cargo test 80+1+1+8+7, suites 60/60, gate_extra, fuzz 300, property 200), but bugs the gate did not catch were found. Ordered by risk:

5. ~~**D54 nested `return` in a fn does not stop**~~ Merged (PR #44): a `set` after a `return` nested in if/for used to still run, and the interpreter differed from `--compile` (S14)
6. ~~**D53 an AI value steers another joint through if/for**~~ Merged (PR #45): this changes the language's meaning. **Owner approved 2026-12-18** (AGENTS.md item 8, recorded in D53). No `.hun` file in the repo changes result. The next release must be 0.MINOR and list it under Breaking changes
7. ~~**The gate could not catch the bugs above because fuzzing never generated these shapes**~~ Merged (PR #48): `scripts/diff_fuzz.py` generates programs with user fns, nested return/break, and AI values in conditions, then compares the interpreter with the compiled binary and checks the D53 property. It runs in Linux CI on every PR (150 cases). Its first round found a codegen bug with fn parameters (D55, PR #46 merged)
8. ~~**The official gate runs only on Windows**~~ Merged (PR #49, D56): `scripts/gate.sh` + `scripts/preflight.sh` and the CI job `gate-linux`. `gate.cmd` is still the main gate and was not touched
9. **Gaps recorded in D53 but not closed**: `present(proposal_<j>)` and `guarded_ok(<j>)` were closed by D89 (PR #136, in v0.12.0). `overruns()` and `present(<joint>)` stay open and recorded in `KNOWN_ISSUES.md`
10. **Unmerged work that needs the owner's decision**: PR #43 `chief/d52-correction` (D52 corrects the "M6 COMPLETE" claim), branches `hermes/long-term` (D47), `hermes/phase0b-architecture` (D48) and `hermes/phase0b-cognitive-docs` (D49), and the draft PRs #77 (audit of v0.9.0) and #89 (formal-verification study, research only). D numbers can collide if they are merged out of order. PR #99 (audit of 2026-12-19) was closed without merging on 2026-12-22; its open defects A-15 and A-17 are in `KNOWN_ISSUES.md`, and the full audit stays on branch `claude/audit-2026-12-19`
11. **macOS arm64**: CI/release moved to `macos-15-intel`, which is retired in Aug 2027 (D51). Plan arm64/universal first
12. **Indexing `name[i]`** (KNOWN_ISSUES): its meaning must be decided before the lexer is opened up
13. **M6 one slice at a time** per the approved criteria (D46), and MODEL_PATH stage 1 only (RED test first)
14. ~~**Hazard benchmark, HUN versus Python + a guard library**~~ Run (D59 criteria, D2 run recorded in D83, PR #116 merged 2026-12-19). Pre-registration in `docs/D2_HAZARD_PREREG.md`, results in `docs/D2_HAZARD_RESULTS.md`: 20 tasks, 120 programs written by AI models, U_all HUN 23 versus Python + guardlib 32, RU 0.281, below the 50% stop rule; P_unsafe 11/60 versus 14/60 with overlapping intervals. The owner accepted the result and chose to pivot toward a library or a policy DSL (2026-12-20). Draft PR #70 was closed and its guardlib and oracle went in with #116. The owner chose the policy file as the pivot's first form (D95, 2026-12-20); the prototype is in `measure/policy/`. ~~Next: plan its product form~~ Done: the owner chose a CLI command (D97, 2026-12-21), `hun-interp policy check` and `policy compile`. A later run with programs written by engineers who did not build HUN is pre-registered and approved (D96, `docs/D3_OUTSIDE_AUTHORS_PREREG.md`); authors are unpaid volunteers (2026-12-21); it starts when the owner has chosen the number of authors and recruited them. Adding a Rust baseline is proposed in the audit (PR #77) and needs a new D entry

15. ~~**Integration first, P0 from the v0.9.0 audit**~~ Done in v0.10.0 (owner approved 2026-12-18), together with D67 to D69:
    - Make the published docs match v0.9.0 (README, website, this file, SAFETY_CONTRACT, KNOWN_ISSUES, the DECISIONS index, BENCHMARKS, the ROS 2 README)
    - A docs consistency check in `scripts/gate_extra.py`
    - Draft D entries, each for a separate owner decision: a rate cap measured in time, not per round; a bounded record of consumed proposals; a per-joint outcome in `StepReport` so a hold is not reported as plain `Accepted`
    - Close issues #55 and #56, which v0.9.0 delivered
16. **After P0** (proposed in the audit, not yet approved): move proposal freshness into the bridge with tests, fault injection for the bridge and typed API, real ROS 2 in CI, a local model through `AiProvider`
17. **Open issues placed into v0.10.x** (order approved by the owner 2026-12-18). Checked against `main` at `d34edef`, after D67 to D69 were merged. No issue is fully done, so none is ready to close. Tiers are by safety impact: tier 1 can change whether a bad command reaches a motor or whether anyone can tell afterwards, tier 2 is evidence, tier 3 is adoption.

    | Order | Issue | Tier | Status on `main` | Next step |
    |---|---|---|---|---|
    | 1 | #54 Adversarial suite | 1 | Done; issue closed. The corpus in `adversarial/` (110 programs), `tests/fault_injection.rs`, `scripts/diff_fuzz.py` and `scripts/property_smoke.py` exist. `tests/adversarial_expected.rs` now checks every `adversarial/` program against `adversarial/expected-outcomes.txt` in `cargo test`, run plain and with inputs, including the reason for each rejection; all 110 match. `diff_fuzz.py` now generates the D69 shape and catches the v0.9.0 S5 origin bug that the older suites missed. Fault campaigns for the typed API and the bridge line protocol found a held AI target applied later (fixed, D73) and two bridge input bugs (fixed); see `docs/FAULT_INJECTION.md` | ~~Add an expected-outcome check for every `adversarial/` case to the gate~~ Done. ~~Add the D69 shape to `diff_fuzz.py`; probe the bridge and the typed API~~ Done |
    | 2 | #58 Structured audit log | 1 | Done in v0.11.0 (D74); issue closed. `hun-ros2-bridge --audit-log` appends a SHA-256-chained JSON Lines record per request (inputs, source label, times, the exact reply), written before the reply goes out; `--replay` reruns a log against a program and lists the steps that differ. The `HOLD(zero)` missing-sensor line now names the joints it kept | ~~Fix the `HOLD(zero)` log text~~ Done. ~~Append-only log in the bridge and a replay tool~~ Done. Typed-API and C ABI hosts write their own records (KNOWN_ISSUES) |
    | 3 | #53 Benchmark against hand-written guards | 2 | Merged (PR #97); the issue is still open. `examples/guard_compare` runs the cube robot simulation through hand-written Rust and Python guards, HUN from Rust (typed API) and HUN from Python (C ABI), 550 runs each, with a method written before the first run. Results in `docs/GUARD_COMPARISON.md`: correctness, time per check, peak RSS, lines of code and the same seven authoring mistakes, with where HUN loses. It found that the C ABI passes a NaN sensor reading to the program as present (`KNOWN_ISSUES.md`). Timing of the interpreter itself stays in `docs/BENCHMARKS.md` (#74) | Close #53. The C ABI and CLI now treat a non-finite sensor reading as Missing, as the typed API does (D76, v0.11.0). The D59 hazard benchmark (D83) asks a different question (independent authors) and is not needed for #53 |
    | 4 | #57 Real LLM in simulation | 2 | Open. Only the `AiProvider` seam exists (D25); no real model has produced a proposal | The owner first picks the model and where it runs: a local model is a new dependency (AGENTS.md), and a hosted one may cost money. Keep it outside the core crate and record how often HUN rejects real model output. Audit P2-2 |
    | 5 | #59 C ABI from Python and C++ | 3 | Examples done; the issue is still open. `examples/python/policy_demo.py` and `examples/cpp/policy_demo.cpp` enforce the policy file `examples/policy/pick_arm.toml` through the session API and print a result per joint. `tests/policy_examples.rs` runs both on Linux and the Python one on Windows. Earlier: the stateless example `examples/c_abi_consumer.py`, C ABI fault tests (D64) and per-joint outcomes (D71) | ~~A Python session example and a small C++ example built and run in Linux CI~~ Done. Close #59 |
    | 6 | #60 Docs site and getting started | 3 | Partly done. `.github/workflows/pages.yml` deploys `docs/` on every push to `main`, and `docs/index.html` has Architecture and Install sections. `docs/QUICKSTART.md` is the 10-minute getting-started page for the policy file; `tests/policy_examples.rs` runs its commands after the build step and compares their output with the page | ~~Add a getting-started page that a new user can follow in 10 minutes on Linux, and check its commands in CI~~ Done. Close #60 |
    | 7 | #61 Evaluation kit | 3 | Open. Only the offline ROS 2 demo exists; the issue templates have no evaluation feedback form | Waits for rows 5 and 6 and for real ROS 2 in CI (audit P2-1). Then one container, the demo, the reject log from #58, and a feedback issue template. Audit P3-1 |
    | 8 | #62 Research notes on HUN's edge | 3 | Partly done in draft #77 (`docs/audit/PRODUCT_STRATEGY.md`: positioning, where the external review is right and wrong). The sustainability question is not answered | The owner first decides where audit documents live (#77) and anything on licence or money. Then a short note that answers the three questions using the #53 results |

18. **Overrun limit from the FTTI** (TODO from D86): the trap after 10 consecutive reflex misses is fixed. Let a robot set its limit of consecutive misses from its fault-tolerant time interval. Needs an owner decision. The other half, what happens to a rate-unit joint on a trap, a reject or a missing sensor, was decided by the owner on 2026-12-22: a session sets it to 0 (D103)
19. ~~**A-15 and A-17 need owner decisions** (`KNOWN_ISSUES.md`): whether a `ratelimits` row may carry a time unit such as `rad/s`, and whether a trapping round's commands stand (SPEC section 11)~~ Decided by the owner 2026-12-22 and fixed on main for the next release: a cap with a time unit is a compile error (D98), and a round that traps releases none of its new commands (D99)

## Milestones

| | Name | Status | Exit criteria |
|---|---|---|---|
| M1 | Language foundation | Passed at interpreter level | parser, type/unit checker and interpreter have tests and do not crash on malformed input |
| M2 | Safety and effect system | Passed at interpreter level (K-01 closed) | every invariant in `AGENTS.md` has a test that proves it |
| M3 | AI-native language | Passed (exam set 4: HUN 20/20 = Python 20/20 on new tasks, SPEC locked at 107bb2d2) | measured results from item 2 and a real provider from item 4 |
| M4 | Learning and evolution | Measured again 2026-12-22 with a baseline check: 5/5 killed (`evolution/README.md`) | a loop that proposes, measures, then accepts or discards, in which the judge cannot edit its own exam |
| M5 | Native compiler | slice 1 passed (`.hun → Rust` transpiler, no LLVM) | output matches the interpreter on every test program |
| M6 | AI brain | Measurement criteria approved by the owner (D46, `docs/M6_MEASUREMENT_CRITERIA.md` sha256 98844dbf…). No code yet; slice-by-slice planning may begin | perception, memory and planning work in simulation, with measurement criteria (P1–P5/M1–M4/L1–L4 and the pass values in §5 of the criteria document) |
| M7 | Robotics simulation | Pick-up demo exists | a multi-step task in MuJoCo in which every waypoint passes through HUN |
| M8 | Advanced robotics | Not started | balance and multi-joint coordination in simulation |
| M9 | Self-evolving ecosystem | Not started | adapts the language and runtime by itself under a gate it cannot edit |

98844dbf… is the sha256 of the approved draft, as recorded in `DECISIONS.md` D46. The file in the repo has changed since then (approval notes, and the English translation recorded in D60), so its own sha256 differs.

A robot like the ones in *Detroit: Become Human* is a long-term direction, not a capability that exists today. Simulation only.

## Proposal appendix: Cognitive Stage A–H mapping table (not a parallel work order)

**The only official work order is this file (`ROADMAP.md`).** Do not create a parallel numbering of stages. `docs/ANDROID_ROADMAP.md` is a **proposal appendix** that breaks M6/M7/MODEL_PATH into Stages A–H for architecture planning only. It is not a second roadmap and has no force until the owner approves it. Whether a stage starts or passes is always decided by milestones M1–M9 and the criteria in the source documents.

| Stage in the appendix (proposal) | Maps to the official work order | Decision criteria (source; do not edit) |
|---|---|---|
| Stage A — Perception | M6 perception slice (P1–P5, `docs/M6_MEASUREMENT_CRITERIA.md` §2) | P1–P5 criteria + `silent_wrong=0` (M6 §2/§5) |
| Stage B — Memory | M6 memory slice (M1–M4, M6 §3) on `Session` (D40) | M1–M4 criteria (M6 §3/§5) |
| Stage C — Planning + first Adapter | M6 planning slice (L1–L4, M6 §4) + MODEL_PATH stage 1 as a stub/planner | L1–L4 criteria (M6 §4/§5); MODEL_PATH §2 if an exported model is claimed |
| Stage D — Reasoning/Belief | an extension of M6 (no separate milestone yet; stays under M6 until the owner sets one) | must pass the M6 §5 criteria before any claim; Belief is a message outside the language (proposal) |
| Stage E — Learning | MODEL_PATH stage 3 (autodiff/small JEPA) and/or stage 5 (world model), approved stages only | per-stage MODEL_PATH criteria + a compiled backend matching the interpreter (M5/S14) before real training; GPU measured outside CI with frozen files |
| Stage F — Model Router | MODEL_PATH stage 1 in full (swappable provider) | MODEL_PATH §2 criteria + the INTERFACES §9 contract (proposal) |
| Stage G — Self/Affective/Personality | no source milestone; an entirely new proposal under M6/M9 in the future | new measurement criteria must be approved by the owner before starting; no claim of real consciousness or feelings |
| Stage H — Integration | M6 overall criteria (§5) + M7 multi-step tasks in simulation | the M6 §5 overall criteria together + simulation figures pinned before the run |

M5 (native compiler) is a **precondition** for Stage E and for measuring with a compiled binary: never claim figures from a compiled binary that has not been proven to match the interpreter under the M5 differential criterion (S14).
