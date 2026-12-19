# INTERFACES — contracts between layers for the HUN Cognitive Architecture

Status: **a companion to `docs/HUN_ANDROID_COGNITIVE_ARCHITECTURE.md` (Phase 0b); an architectural proposal, not existing syntax or code**

> This label applies to every section of this file: every function/contract/table below is a **proposal, not existing syntax/code**, unless it is clearly marked as a fact from the repo (with a file/document reference). Items marked "assumption" are conditions the owner/reviewer must confirm before anyone claims this contract works.

This file answers one question: **what each layer hands to the next, in what form, what the next layer can trust, and which points must never be bypassed.** It does not design the internal functions of each layer (that belongs to each slice's code plan). It is the shared contract that lets Perception → Memory → Reasoning → Planning → Learning/Self-Model/Affective/Personality fit together without changing the HUN brain and without breaking the single `guard` gate.

This contract is tied to two companion files:

- `docs/COGNITIVE_DATA_CONTRACT.md`: defines the data types (`Observation`, `Belief`, `MemoryRef`, `Goal`, `Plan`, `ActionProposal`, `Confidence`, `Provenance`) and the timestamp/source/confidence/Missing rules
- `docs/ANDROID_ROADMAP.md`: the order of Stages A–H and the measurable pass criteria for each layer

---

## 1. Interface principles (binding on every contract)

1. **One direction for commands:** decision data flows from the simulated world into the brain and into the motors only through the one approved path: `propose (think, AI) -> present(...) -> unwrap_untrusted -> guard(x, joint) -> set joint`, and for ordinary values `-> guard(x, joint) -> set joint` (M6 §1). Any interface in this file that draws a shortcut to the motors breaks the contract and must be rejected in review
2. **Every cross-layer message carries provenance:** every type in the Data Contract always ends with `provenance` (source/confidence/timestamp/origin). The receiving layer must not strip provenance before passing it on (see Data Contract §9)
3. **Missing is a valid value, not an error:** the sending layer may legally send `Missing` when it has no data (a lost sensor, a model with no answer, memory with no record). The receiving layer must handle it only under `present()` and must not turn `Missing` into zero on the grounds that it is "helping" the sender
4. **Untrusted never becomes Trusted automatically:** a value from an external model (adapter/world-model/LLM/planner) is `Untrusted` until it passes `unwrap_untrusted` in a reflex, and only there. Passing through several layers (Memory → Reasoning → Planning) does not make it more trustworthy (Invariant 3)
5. **The safety layer is independent of the AI brain:** the Safety Gate (`guard` + HIR effect check + `Session` safety state) works and can reject without depending on any model's answer; see §10. If the AI brain dies, answers slowly or answers wrongly, the contract still forces every command through guard as before (no proposal is `Missing`, not an unlock)
6. **Every proposal carries a status label:** every interface in this file is written as a **proposal, not existing syntax/code** until there is a code plan and a separate DECISIONS entry following the repo process

---

## 2. Main data path (Cognitive Loop): contract picture

```
simulated world
  │  (1) raw: joint/sensor state + task figures
  ▼
[Perception]  ──sends──▶ Observation[]  (Data Contract §3)
  │  convert units · drop malformed values · mark Missing/confidence
  ▼
[Memory]      ──reads──▶ Belief / MemoryRef[]  (§4–5)
  │  writes back only what can be recorded (motors_exact/reject_reasons/hold/Observation)
  ▼
[Reasoning]   ──hands──▶ Goal[] + updated Belief  (§6)
  │  decides "what to do now and how much to believe"; does not command motors yet
  ▼
[Planning]    ──hands──▶ Plan (sequence of waypoints)  (§7)
  │  split into an ActionProposal per joint per cycle
  ▼
[Model Router / ModelProvider]  (§9)
  │  picks a provider per sub-problem → returns a scalar per joint as an Untrusted proposal
  ▼
[think: propose <joint> = ai("...")] ──▶ [reflex: present → unwrap → guard → set]
  │                                          │
  └───────────── results back (all read-only) ──────────────┘
    motors_exact · reject_reasons · hold · guarded_ok · overruns · simulated task figures
                          │
                          ▼
        [Learning] [Self Model] [Affective] [Personality]  (§11–12)
        read all results → adjust adapter/world-model/baseline
        never write back into Session/guard directly
```

This loop turns once per control cycle (`Session::step`) or across several cycles at the existing think/reflex rhythm. The interface does not define a new rhythm; it only defines **the type and owner of the messages** flowing in the existing rhythm.

---

## 3. Contract L1→L2: World → Perception (`Observation`)

| Topic | Contract (proposal) |
|---|---|
| Sender/receiver | Simulation World (layer 1) → Perception (layer 2) |
| Type | `Observation` per sensor/joint read per cycle (Data Contract §3) |
| What the receiver can trust | the declared unit matches what the `.hun` program declares (joint/sensor unit in SPEC §2); the value is labelled finite or Missing/confidence |
| What the receiver must **not** trust | that values always stay within limits (an out-of-range sensor is the normal case P2); that values are always finite (NaN/inf is case P4); that there are no gaps (Missing is case P3) |
| Sender's responsibility | send the raw value + raw unit + the simulation cycle timestamp; record the seed/simulation parameters so runs can be repeated |
| Receiver's responsibility | convert units only through unit-checked converters (`to_rad/to_deg/to_m/to_mm`); mark Missing/confidence; **never** substitute values |

Fact reference: a sensor returns `Value<T>|Missing`, usable only under `present()`; converting from the wrong source unit = compile error (SPEC §3–§4, D35). Grouping/noise filtering is future perception slice work (proposal).

## 4. Contract L2→L3: Perception → Memory (`Belief`, `MemoryRef`)

| Topic | Contract (proposal) |
|---|---|
| Sender/receiver | Perception → Memory (layer 3) and Memory → Reasoning (layer 4) |
| Type | `Belief` (the current belief with confidence) and `MemoryRef` (a pointer back to an Observation/run record); Data Contract §4–§5 |
| What the receiver can trust | every `Belief` has full provenance (source/confidence/timestamp); a `MemoryRef` points to a record that can be rerun/audited |
| What the receiver must **not** trust | that a `Belief` is correct (confidence is an estimate, not the truth); that an old record still matches the current world (check timestamp/staleness) |
| Write rule | Memory **may write only** from what has already been recorded: Observation, `motors_exact`, `reject_reasons`, `hold`, task figures. It cannot overwrite session safety state (anchor/origin/spent) directly (§6) |
| Read rule | Reasoning reads `Belief`/`MemoryRef` through a logical `present()` equivalent (present/missing must be distinguishable) and must not treat "no record" as a default value |

Fact reference: `Session` is short-term state memory that persists safety state across steps (D40), and read-back values carry their original origin (D38.2). `Belief`/`MemoryRef` is a **proposal** for a longer-lived memory layer outside the motor path, not a feature of the existing `Session`.

## 5. Contract L3→L4: Memory → Reasoning (`Goal`)

| Topic | Contract (proposal) |
|---|---|
| Sender/receiver | Memory/Perception → Reasoning (layer 4) |
| Type | `Goal` (a measurable goal for the cycle/task) + `Belief` to support the decision (Data Contract §6) |
| What the receiver can trust | a `Goal` has a deciding figure fixed before the run (for example `cube_lift > 0.05m` as in the demo) and provenance showing the goal came from the user/task, not from a model's own guess |
| What the receiver must **not** trust | that a `Goal` is always achievable (an unachievable plan must end as a reject/HOLD with a reason, not by pushing the motors to get there) |
| Scope | Reasoning decides "what to believe, what to do next" as messages/goals. It must **never** send motor commands directly; it always goes through Planning → Adapter → `propose` |

## 6. Contract L4→L5: Reasoning → Planning (`Plan`)

| Topic | Contract (proposal) |
|---|---|
| Sender/receiver | Reasoning → Planning (layer 5) |
| Type | `Plan` = a sequence of waypoints/measurable conditions (Data Contract §7) |
| What the receiver can trust | every waypoint in the plan has a target joint + a unit that matches the joint + success/failure conditions that can be checked from simulation results |
| What the receiver must **not** trust | that waypoints always stay within limits/rate (L2 is the deliberately wrong plan case); that one waypoint value can command several points (consume-once forbids this, L3) |
| Mandatory rule | Planning splits the plan into an `ActionProposal` per joint per cycle only. Computing the final value before a single `set` when using one AI value (D42) is the responsibility of Planning/reflect, not something for the reflex to absorb silently across several points |

Fact reference: a plan in the sense of M6 §4 is the sequence of waypoints that think proposes as proposals. It is not a claim of general intelligence.

## 7. Contract L5→L6: Planning → Action (`ActionProposal`)

| Topic | Contract (proposal) |
|---|---|
| Sender/receiver | Planning → Model Router/Provider → `think` (propose) |
| Type | `ActionProposal` per joint per cycle: a scalar in the joint's unit + `Confidence` + `Provenance` (Data Contract §8) |
| What the receiver (reflex) can trust | the value comes only from that joint's proposal and carries its origin throughout; an unwrapped value can be range-compared before guard (D35.2), but the comparison result is a `bool` that carries no origin to the motors |
| What the reflex must **not** trust | that the value is finite/within limits/within rate; `guard` always rechecks all of this at the `set` point as the last gate |
| Expiry | fact from the repo (D73): a proposal lives for one round. Every round starts with every proposal slot empty, so a proposal the reflex did not use in that round is gone, and an AI that stops sending a target moves nothing. Planning must send a target again every cycle it still wants it |

## 8. Results contract: Reflex/Simulation → all upper layers (read-only)

The only results the upper layers can read are these (facts from the repo: `Outcome` in `src/lib.rs` and SPEC §6/§9):

- `outcome` + exit code (`ok=0, compile_error=2, reject=3, trap=4`)
- `motors` (2 decimals, schema v1) and `motors_exact` (full precision, D41)
- `reject_reasons` (a reason per occurrence, with line) and the `HOLD` line when present
- per-joint outcomes for each step: `commanded` (with `from_ai`), `held`, `rejected` (with a reason) or `unchanged`. The typed API returns them in `StepReport` (D69); the C ABI session step and the ROS 2 bridge return them as `"outcomes"` (D71)
- from the typed API's `StepReport`: `nonfinite_sensors` (readings that were NaN or infinite and so count as Missing, D61/D76) and `unknown_inputs` (names that are neither a joint nor a sensor of the program); every C ABI reply has the same `unknown_inputs` list (D85)
- read-only `guarded_ok(joint)` / `overruns()` inside the program (D18/D19)
- task figures from the simulation (for example `cube_lift`)

**The iron rule of this contract:** any layer that reads results and wants to "fix" something must do it only through the next cycle of `propose`. Examples that break the contract: Perception sees a reject and writes a compensating motor value itself; Memory overwrites the anchor so the next cycle passes the rate check; Learning writes a new confidence value into `Session`. All of these violate the one-direction rule (§1 item 1) and S10/N8.

## 9. Model Router / ModelProvider contract (Hybrid Adapter)

The Router/Provider is the layer that makes "Hybrid" real: the brain stays the same while model providers can be swapped.

### 9.1 Proposed roles (all proposals; there is no router code in the repo yet)

| Component | Duty under the contract |
|---|---|
| **Model Router** | receives an `ActionProposal` request (joint + prompt/context + budget), picks the right provider for that sub-problem (stub/formula planner/external model/JEPA/world-model/LLM through the host) and records which one it chose and why |
| **ModelProvider** | the actual implementation of one model; returns `Some(f64)` or `None`, strictly under the existing `AiProvider` contract |
| **Adapter boundary** | the point where any model output (vector/embedding/text) is converted into a scalar per joint in the joint's unit. After this point the model's intelligence ends and HUN's rules take over |

### 9.2 What the Router/Provider must never violate (tied to the facts of D25)

1. It may return one of two things: `Some(in the target joint's unit)` or `None` (= `Missing`). It must **never** return `0.0` in place of "don't know" (D17)
2. It must not touch `Session` state (`motors`/anchor/origin/spent/proposals). There is no API for that, and this contract forbids creating a shortcut API
3. Swapping the provider must not change the `.hun` program. The same program must give the same result when the stub returns the same value for every provider (the Hybrid smoke test; see Roadmap Stage F)
4. Every answer must carry provenance back into the Data Contract (`source=provider id`, `confidence`, the cycle timestamp) so that `reject_reasons`/measurements can trace who proposed what
5. A slow/hung/panicking provider is a host bug (the trait's `Send` + no-panic contract). It is not a reason to drop `guard` or to extend the deadline automatically

Fact reference: the real seam today is the trait `AiProvider { fn propose(&mut self, joint, prompt) -> Option<f64> }` (`checker.rs:832`) and `run_source_with_provider` (D25), with the test `ai_provider_answers_through_proposal_path_only`. The "Router" is a **proposal** that sits above the existing seam, not something that exists.

## 10. A Safety Gate independent of the AI brain: the independence contract

**The most important architectural proposal in this file:** the Safety Gate must work completely without any model answering even one value.

| Part of the Gate | How it works without AI | Existing reference |
|---|---|---|
| HIR effect check | rejects at compile time programs where `think` commands motors/uses `sense` in the wrong place, or uses Missing outside `present()`; no model needs to run | Invariant 4/6, S7/S8, `hir.rs` |
| `guard` | checks finite + unit matches the joint + limits + ratelimits on every `set`; an unwrapped AI value must pass the same gate | Invariant 1, S1–S3 |
| Origin binding | a value from joint A's proposal cannot drive joint B (compile error + runtime reject) | Invariant 2/3, S4/S5 |
| Consume-once | one episode commands once; reuse = spent-episode reject with a hint | D42, S6 |
| `Session` safety state | anchor/origin/spent/hold persist across steps without asking a model; a wrong seed is rejected at open | D40/D42, S15 |
| HOLD | reject/trap/Missing ends with a hold backed by evidence, not by guessing the next value | SPEC §11, S12 |

Consequence for the contract: if the Router picks the wrong provider, a provider returns NaN, or a world-model proposes a broken plan, the correct result under the contract is a `reject`/`Missing`/HOLD with a reason. Bypassing the gate "to keep the task moving" is never correct. This independence is what lets the Affective/Personality/Learning layers (§11) be added without trusting them.

## 11. Upper-layer contract: Learning / Self Model / Affective / Personality

All four layers are **entirely proposals in this phase**, and they share three contract rules fixed before the details:

1. **Read-only from the motor path:** the input of all four layers is the results in §8 + records in Memory only. There must be no write path back into `Session`/`guard`/motors
2. **Output has one exit:** whatever these layers produce (a better policy, confidence values, provider selection weights, response style) must leave through the next cycle's `Belief`/`Goal`/`ActionProposal` and pass `guard` like every other message
3. **No claims of consciousness/feelings:** "Self Model" in this document means **a measurable model the system keeps of itself** (for example predicting its own overruns/rejects from history), and "Affective/Personality" means **adjustable, measurable behaviour parameters** (for example how cautious proposals are, reporting style). Neither is a claim that the robot has real feelings, a self, or subjective experience of any kind (see `docs/ANDROID_ROADMAP.md` Stage G–H and `docs/HUN_ANDROID_COGNITIVE_ARCHITECTURE.md` §14, risks and open questions U-1–U-6)

| Layer | Inputs the contract allows | Outputs the contract allows | Forbidden |
|---|---|---|---|
| Learning | run records + separate training/test sets that are already frozen | a new model/adapter parameters that propose better proposals than before on the measurement set | training that touches the motors during training; setting criteria after seeing results |
| Self Model | its own history of `overruns`/`rejects`/`guarded_ok` | a risk prediction for the next cycle as a `Confidence` attached to a `Belief` | overwriting the real counters in `Session` |
| Affective | task figures + reject/HOLD results + goal progress | parameters that adjust pacing/caution (for example choosing to send proposals further from the limit edges) | claiming to be "emotion/feelings"; changing `limits`/`ratelimits` itself |
| Personality | reporting policy and measurable provider-selection patterns | a consistent, auditable answer/reporting style | claiming to have a real self/identity; bypassing `guard` for appearances |

## 12. Assumptions this contract depends on (must be confirmed before real use)

| Code | Assumption | Impact if false |
|---|---|---|
| A-1 | the simulated world can inject sensors/prompts deterministically and record the seed | the L1 contract and all measurement criteria cannot be rerun |
| A-2 | the simulation host can run a single `Session` for the whole task (not stopped mid-session) | memory across steps breaks; this must be accepted as a gap like N8, not claimed as continuous |
| A-3 | an external provider returns a scalar in the joint's unit in the correct format (even if the value is semantically wrong) | the adapter boundary breaks; a wrong-unit value must be caught by `guard`/types at the source, not at the destination |
| A-4 | the project owner approves the scope of the upper layers (Learning/Self/Affective/Personality) as separate work after M6 passes its criteria | if not approved, §11 and Roadmap Stage G–H are only a record of a proposal and carry no planning weight |
| A-5 | every upper layer accepts measurement on a held-out benchmark (Roadmap) as the deciding criterion, not qualitative impressions | if not accepted, this document must not be cited as "passing" with any evidence other than a frozen measurement set |

---

*This file is a Phase 0b companion (docs only). All interfaces are proposals, not existing syntax/code, and have no effect until the owner approves them with a record in `DECISIONS.md` following the repo process.*
