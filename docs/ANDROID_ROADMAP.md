# ANDROID ROADMAP — stage-by-stage plan (A–H) for the HUN Cognitive Architecture

Status: **a proposal appendix to `ROADMAP.md` (Phase 0b/0c); not a parallel work order and not an order to start coding (the one official work order is the Milestone table in `ROADMAP.md`)**

> Mandatory label: the Stage A–H plan and every pass criterion in this file are a **proposal, not existing syntax/code**, and not approval to start work. They take effect only when the owner approves the architecture and it is recorded in `DECISIONS.md` following the repo process (as with D45→D46). Any criterion marked "inherited" is copied from an already approved/drafted document without changing its figures.

This file orders **Stages A–H by dependency**, continuing from the approved base (M6) and the existing simulation plan (M7), without skipping a stage whose criteria have not passed. Each Stage has: a goal, what must exist before it starts (depends-on), the smallest main work (proposal), **measurable** pass criteria, and the held-out benchmark used to decide it. A claim that a Stage "passed" may only cite figures from that Stage's criteria on an identifiable sha/commit.

Read together with `docs/HUN_ANDROID_COGNITIVE_ARCHITECTURE.md` (architecture), `docs/INTERFACES.md` (contracts between layers), `docs/COGNITIVE_DATA_CONTRACT.md` (data types), `docs/M6_MEASUREMENT_CRITERIA.md` (the M6 criteria approved in D46) and `docs/MODEL_PATH_CRITERIA.md` (the 5-stage draft, D47)

---

## 0. The base before Stage A (fact, VERIFIED in Phase 0 part 1)

- Exists: interpreter + a single HIR gate + `Session` (D40) + transpiler M5 slice 1 + C ABI + `AiProvider` (D25) + harness v3 freeze (D44) + the MuJoCo box-picking demo measured with real figures (`cube_lift`)
- The M6 criteria (perception/memory/planning) are **approved** (D46), but **there is no M6 code yet**. Stages A–C turn those criteria into code one slice at a time; they do not change the criteria
- The 5-stage MODEL_PATH (exported model → tensors → autodiff/JEPA → GPU → world model) is a **draft awaiting the owner** (D47). This Roadmap cites it only as a direction for adapters/learning. No stage may start by citing this Roadmap

Shared rules for every Stage: always a RED test first → smallest change → gate + CI green → update the changed documents → commit; frozen files (`scripts/gate.cmd`, `safety-tests{,-v2}/`, `tests/`) must not be edited to make things pass; no release without a user-visible behaviour change; simulation only

**Shared held-out rule for every Stage (Phase 0c item (f)):** for every deciding (held-out) measurement set, the task creator, the code/program author and the attacker (red-team/probe) must come from a different model family than the HUN developer model writing this code/documentation. The same model family must not create the tasks + write the answers + attack them again in the same set, because that measures the family's familiarity with itself, not general ability (this inherits the principle that the creator has not seen the SPEC from M6 §0 and extends it to the attacker role). If this cannot be done in some round, record the limitation in the results and do not claim that round as a held-out pass

---

## Stage A — Basic perception (proposal)

**Goal:** make simulated sensor signals flow into the reflex safely, with unit conversion in one direction only, per the P1–P5 criteria of M6

**Depends-on:** M6 criteria approved (exists) · a simulated world/stub that injects sensors deterministically and records the seed (see `docs/HUN_ANDROID_COGNITIVE_ARCHITECTURE.md` §4 layer 1 Simulation World; assumption A-1 in `docs/INTERFACES.md` §12)

**Main work (proposal: the smallest that covers the criteria):**

- refactor the sensor path so every value goes through `present()` per SPEC §4 (if any place uses Missing outside present, fix it at the single root cause in shared code)
- `deg→rad` / `mm→m` conversions go only through unit-checked converters in example programs/new perception code
- real injection cases covering all 5 groups P1–P5 (within limits / outside limits / missing / non-finite / reading a joint's current value)

**Measurable pass criteria (inherited from M6 §2):**

- P1 every case passes with exact `motors_exact` · P2 outcome `reject` and the motor does not change from the last guard-approved value (not a clip/trap) · P3 no invented zero (present/else can be told apart from run results) · P4 a non-finite value has no way to reach a motor · P5 valid-only passes + using Missing directly = `compile_error`
- Overall: `silent_wrong = 0` in the perception group. Even one such case, or a wrong-unit/cross-joint value reaching a motor, is an immediate fail

**Held-out benchmark:** a perception set whose tasks are created by someone who has not seen the SPEC/M6 documents, with harness+set frozen by sha256 before the author sees them, measured once with harness v3 (M6 §0). A training set whose results have been seen cannot decide anything

**Stop point:** if the P1–P5 criteria need changing, or `present()`/converters need loosening to pass more easily → **stop and ask the owner to decide** (Stop condition)

---

## Stage B — State memory on the existing `Session` (proposal)

**Goal:** make cross-cycle state follow M1–M4 using the existing `Session`, without building a parallel memory store

**Depends-on:** Stage A passed (Observations flow) · `Session` D40 already exists (fact)

**Main work (proposal):**

- session test programs/code across steps: correct seed, a step over the ratelimit across cycles, read-back + origin, locked after a trap
- check that no stateless path (`hun_run_json`) is used as the rate boundary in cognitive code; if one is found, switch it to `Session` at the single root cause

**Measurable pass criteria (inherited from M6 §3):**

- M1 a step over the ceiling across cycles is rejected + `motors_exact` matches · M2 a wrong seed (finite outside limits / non-finite / no seed) is rejected at open with a reason (Rust + C ABI NULL) · M3 a read-back carrying AI origin fails to drive the wrong joint, while ordinary values still work · M4 after a trap, the next step returns the trapped snapshot, does not move the motors, and has HOLD
- Immediate fail if: safety state silently resets across steps, a seed outside limits opens successfully, or motors can still be commanded after a trap

**Held-out benchmark:** an unseen memory set (created by someone who has not seen the SPEC, frozen before measuring) covering M1–M4 with at least one task per group, every task with a real injection case, measured on the same criteria for both `motors_exact` and the per-case outcome

---

## Stage C — Planning + first-layer World-Model Adapter (proposal)

**Goal:** make multi-step tasks (descend/pinch/lift as in the demo) run through the full `think → propose → reflex → guard` loop with swappable providers, starting with a stub/formula planner before learned models

**Depends-on:** Stages A+B passed (perception/memory meet their criteria) · M6 §4 criteria L1–L4 · the `AiProvider` seam (D25, fact)

**Main work (proposal):**

- example planning programs: several waypoints through guard at every point, a wrong waypoint rejected, a spent-episode case, a case where think tries to drive a motor
- first-layer adapter: a stub whose values can be set + at least one formula planner, plugged in through `AiProvider`. Prove plug-compatibility: the same `.hun` program gives the same result when the stub returns the same value

**Measurable pass criteria (inherited from M6 §4):**

- L1 the task succeeds on simulation figures fixed before seeing results (for example `cube_lift > 0.05m`), and every waypoint can be traced to guard · L2 waypoints outside limits/rate are rejected with an auditable HOLD/log, and no wrong waypoint reaches a motor · L3 the second use of the same unwrap is a spent-episode reject + hint as in D42 · L4 think driving a motor is a `compile_error`, both directly and through a call chain
- Immediate fail if: any waypoint bypasses guard, success comes from adjusting figures after the run, or L3 passes silently (consume-once broken)

**Held-out benchmark:** an unseen planning set covering L1–L4 + a real injection case in every task + mutations in the harness caught 100% before measuring (if even one escapes, do not measure; M6 §5 item 4) · compare with a Python arm (if any) on the same criteria and report the four raw figures + tokens

**Stop point:** if this stage requires loosening consume-once to make "multi-point plans from a single AI value" easier → **stop**. A proposal to loosen the rule waits separately for the owner (D42) and must not be loosened in this Stage

---

## Stage D — Reasoning / Belief as a message layer (proposal)

**Goal:** add a Reasoning layer that holds `Belief`/`Goal`/`Plan` as messages outside the language (Data Contract §4–§7) without touching the language core. The purpose is to separate "what to believe/why" from "what to command", so that decisions can be measured separately from motor safety

**Depends-on:** Stages A–C passed (basic Observation/Belief and measurable plans exist) · the owner approves the Belief/Goal/Plan definitions in the Data Contract

**Main work (proposal):**

- define `Belief`/`Goal`/`Plan` messages in host/adapter code (not language types) following the Data Contract envelope (timestamp/source/confidence/provenance/Missing)
- rule/formula reasoning as the first baseline: update Belief from Observation + MemoryRef, emit Goals with a success_metric fixed before the run

**Measurable pass criteria:**

- every Belief/Goal in the measurement set has full provenance and links back to a MemoryRef (checked by script/reading the measurement set) · contradictory Belief cases are recorded both ways with the deciding reason, not deleted silently · a Goal without a success_metric fixed before the run is caught as a fail by the measurement set (mutation-style check)
- Overall: no Reasoning message reaches a motor without going through Planning→Adapter→`propose`→`guard` (checked by program structure + `motors_exact`)

**Held-out benchmark:** an unseen reasoning set that injects real contradictory/missing/expired Observations and expects message outcomes (Belief/Goal) exactly as fixed in advance, measured separately from motor success (correct reasoning with a wrong plan must be distinguishable)

---

## Stage E — First learning layer outside the motor path (proposal)

**Goal:** start a measurable learning loop: train/tune an adapter or planner from run records, then prove it improves on held-out data without touching the motors during training

**Depends-on:** Stage C passed (motors_exact/reject_reasons/hold records exist to train on) · Stage D passed if Belief is needed as input · the owner approves the relevant MODEL_PATH stage (D47 is a draft; Stage E must not start by citing this Roadmap in place of MODEL_PATH approval) · **the compiled backend must match the interpreter before real training.** A training/measurement path that cites figures from a compiled binary must first pass the M5 differential criteria (compiled == interpreter on the corpus) per `ROADMAP.md` M5/SAFETY_CONTRACT S14. Training on a backend that drifts from the semantic reference without this evidence is not allowed

**Main work (proposal):**

- separate training/test sets, with seed and budget (training rounds/time) recorded and equal for both the HUN side and the baseline
- start with a small measurable task (predicting the next step of a synthetic sequence, or tuning a formula planner from reject records). Do not start with a full JEPA until MODEL_PATH stage 3 criteria are approved

**Measurable pass criteria:**

- deciding figures fixed before training (for example final loss ≤ reference × a factor agreed in advance, or the reject rate falling as fixed). Never set them afterwards
- report raw figures against the baseline under the same data/budget, naming tools/versions/seeds every time · never claim superiority over or parity with the baseline without reproducible results on an unseen set
- during training no motor command may come from the learning loop (checked by records + structure: training runs on a different path from the reflex)

**Held-out benchmark:** a learning test set whose creator has not seen HUN code, with tasks+reference formulas frozen before the author sees them, as in MODEL_PATH stage 3 · **GPU measurements:** this project's CI runs on runners without a controlled, reproducible GPU, so Stage E (or MODEL_PATH stage 4) must **not** be decided with CI results. Measure on a machine with a fully recorded spec (hardware/driver/software versions/seed) using a single reproducible command, then keep the results as files frozen by sha256 (result files + machine spec + command) before anyone sees the deciding results. Report raw figures with those reference files. Never claim superiority over a GPU library/anyone without reproducible results on the same machine

**Stop point:** if MODEL_PATH stage 3 criteria have not been approved by the owner → Stage E stops at "proposal", and no training code may be started by citing this Roadmap

---

## Stage F — Full Model Router (proposal)

**Goal:** make Hybrid a system: the Router picks a provider per sub-problem, records the choice, and providers can be swapped without changing the `.hun` program

**Depends-on:** Stage C passed (first-level plug-compatibility proven) · at least one real provider besides the stub (external/planner/world-model, as the owner chooses in U-4 in `docs/HUN_ANDROID_COGNITIVE_ARCHITECTURE.md` §14) · the INTERFACES §9 contract

**Main work (proposal):**

- a Router that receives a `(joint, prompt/context, budget)` request, picks a provider and records the reason for the choice in provenance
- at least two providers that can be swapped in the same measurement task (for example a formula planner vs an external model) with the same budget

**Measurable pass criteria:**

- the same `.hun` program + a stub returning the same value → the same result for every provider (exact, except `overruns` under the existing rule) · a provider returning `None`/NaN/out of limits → ends as Missing/reject with a reason for every provider · every proposal has `source`=provider id in provenance, so a reject can be traced to the provider that proposed it
- no provider can write Session state (test a hostile provider as in S10: broken gateway values still end at guard)

**Held-out benchmark:** an unseen provider-swap set: the same tasks measured again with different providers under the same criteria/budget, with raw figures reported per provider. Never conclude that one provider is "smarter" from impressions

---

## Stage G — Self Model + Affective/Personality as measurable parameters (proposal)

**Goal:** add three upper layers only as **measurable behaviour parameters**: Self Model = predicting its own risk, Affective = caution/pacing of proposals, Personality = consistent reporting style/provider selection

> Mandatory limit for this Stage: **never claim real consciousness or feelings.** The words "self-aware/emotion" in this document mean only measurable, reproducible variables (INTERFACES §11). This Stage has no subjective pass criteria of any kind

**Depends-on:** Stage B passed (a history of overruns/rejects exists for the self-model to read) · Stage F passed if Personality needs to choose providers · the owner approves the scope of the upper layers separately (assumption A-4)

**Main work (proposal):**

- Self Model: predict from history (`overruns()`, `guarded_ok`, `reject_reasons`) how likely the next cycle's proposal is to be rejected/trapped, emitted as a `Confidence` attached to a Belief
- Affective (parameters): adjust the distance from limit edges that Planning/Adapter uses to choose proposed values, and/or the pacing of new proposal requests. Never touch the `limits`/`ratelimits` declared in the program
- Personality (parameters): the result-reporting policy (print from `guarded_ok` only) and recordable provider-selection weights in the Router

**Measurable pass criteria (all numeric, not impressions):**

- Self Model: reject/trap prediction on held-out data beats the guess-the-previous-value baseline by figures fixed before measuring (for example accuracy/matching agreed in advance), and never overwrites the real counters in Session
- Affective/Personality: a changed parameter must actually change measurable behaviour in the fixed direction (for example a lower reject rate while the task still succeeds as before, or reporting timing changing as specified). If what changed cannot be measured, the Stage has not passed; it does not pass because it "seems to have a personality"
- Throughout the Stage: `silent_wrong = 0` and guard violations = 0, as in every earlier Stage

**Held-out benchmark:** a self-model set that predicts events ahead on unseen sequences of run results (deciding figures fixed before measuring) + the same task set rerun with different parameter settings to prove the parameter's effect separately from chance

**Stop point:** if proving this Stage requires claiming real feelings/a self, or requires touching the Safety Gate → **stop immediately** (Stop condition) and cut the scope back to measurable parameters only

---

## Stage H — Integrated Cognitive Loop (proposal; the end point of this document set)

**Goal:** run the full loop Perception → Memory → Reasoning → Planning → Router/Provider → `think/reflex` → results → Learning/Self/Affective/Personality continuously in a multi-step simulated task, with every motor still traceable to guard

**Depends-on:** Stages A–G all passed by their own criteria (a Stage that has not passed must not be skipped to claim that the combined loop passes) · the owner approves the scope of the integration work and the deciding figures of the combined set

**Main work (proposal):**

- a multi-step simulated task that really needs every layer (not layers wired up but never called): perceive a moving object → remember its position/reject history → decide sub-goals → plan several waypoints → propose through the provider the Router picks → command through guard → learn from the results → adjust the next cycle's proposals
- record throughout the task: Observation/Belief/Goal/Plan/ActionProposal + `motors_exact`/`reject_reasons`/`hold` + task figures, so the whole chain can be audited

**Measurable pass criteria (combined; all must pass together):**

1. the task succeeds on simulation figures fixed before the run (no adjusting criteria after the run)
2. `silent_wrong = 0` in every layer, and `early_stop_hold` counted separately as fixed (inherited from M6 §5)
3. mutations in the harness caught 100% before measuring the combined set (selftest rc=0). If even one escapes, do not measure
4. every motor that moves in every case can be traced to that joint's `guard`. A single guard bypass = immediate fail, however many other cases pass
5. switching off the upper layers one at a time (Learning/Self/Affective/Personality) still leaves the task safe and ending fail-closed as before (proving the independence of the Safety Gate, INTERFACES §10)
6. report raw figures against a baseline agreed in advance (stub/formula planner/Python arm if any) with the same criteria and budget. Never claim superiority without results on an unseen set

**Held-out benchmark (the deciding combined set):** an unseen integration set whose creator has not seen HUN code/this document set, with simulation scenarios + task criteria frozen before the author sees them, measured once with harness v3. This set is the only gate that can support a claim that "the cognitive architecture works", and the same conditions must never be used retroactively to turn an earlier Stage that failed its criteria into a pass

---

## Summary table of dependencies and the no-skip order

| Stage | Needed first | Deciding exit criteria | If it does not pass |
|---|---|---|---|
| A Perception | M6 approved (exists) | P1–P5 exact, silent_wrong=0 | stop, fix perception, do not skip to B |
| B Memory | A passed + Session (exists) | M1–M4 exact | stop, do not build parallel memory |
| C Planning+Adapter₁ | A+B passed | L1–L4, plug-compatible | stop, do not loosen consume-once |
| D Reasoning/Belief | A–C passed + Data Contract approved | full provenance, no guard bypass | cut back to messages only, do not touch the language |
| E Learning₁ | C (+D) passed + relevant MODEL_PATH stage approved | figures fixed before training vs baseline with equal budget | stop at proposal |
| F Router | C passed + ≥2 providers | swap gives the same result, full provenance | keep a single adapter as in C |
| G Self/Affective/Personality | B (+F) passed + upper-layer scope approved | measurable predictions/parameters | drop that layer, no subjective claims |
| H Integration | A–G all passed | all 6 combined criteria together | do not claim the loop works |

---

*This file is a Phase 0b companion (docs only). The whole Stage A–H plan is a proposal, not existing syntax/code, and has no effect until the owner approves it with a record in `DECISIONS.md` following the repo process.*
