# COGNITIVE DATA CONTRACT — data type contract for the HUN Cognitive Architecture

Status: **a companion to `docs/HUN_ANDROID_COGNITIVE_ARCHITECTURE.md` (Phase 0b); an architectural proposal, not existing syntax or code**

> Mandatory label: every type/field/rule in this file is a **proposal, not existing syntax/code**, unless it is marked as a fact from the repo with a reference (file/document/test). This file creates no new type in the language, does not change `SPEC.md` and does not change any code. It is only a data contract between layers, which needs separate approval before it becomes a code plan.

This file defines **8 types** that flow between the layers of the cognitive stack: `Observation`, `Belief`, `MemoryRef`, `Goal`, `Plan`, `ActionProposal`, `Confidence`, `Provenance`. Every type **must** have the shared set of fields below (§2) and is tied to three mechanisms that really exist: `AiProvider` (D25), `Session` (D40) and `Untrusted`/`Guarded` provenance (SPEC §6). This is not the design of new language types. It is the message format the layers pass to each other before the HUN brain receives them as proposals/sensors under the existing rules.

Read together with `docs/INTERFACES.md` (who sends what to whom) and `docs/ANDROID_ROADMAP.md` (which layer to build first and how to measure it).

---

## 1. How to read this file

- Sections marked **"Fact (exists)"** can be cited from the current repo and rechecked with the named file/test
- Sections marked **"Proposal"** are formats proposed for the layers to share; no code supports them yet
- Sections marked **"Assumption"** are conditions that must be confirmed, with the impact if they are false
- The word "must" in this file means **a condition of the proposed contract** (for anything that claims to conform to it), not a rule of the existing HUN language

## 2. Shared fields every type must have (proposal: provenance envelope)

**Envelope definition (Phase 0c, fixes a circular definition):** the envelope is the shared set of fields **embedded in each main message type** (embedded inside, not wrapped around the outside). `Confidence` (§10) and `Provenance` (§11) are **components of the envelope**, not independent messages that the envelope wraps again. In other words, there are 6 main message types (`Observation`, `Belief`, `MemoryRef`, `Goal`, `Plan`, `ActionProposal`), and each embeds one envelope that contains the `Confidence` + `Provenance` (+ `timestamp`/`source`/`Missing`) components. §10–§11 define only those two components; they do not create a 7th and 8th message type needing an envelope of their own.

Every main message (the 6 types above) must embed this same envelope:

| Field | Type (proposal) | Meaning |
|---|---|---|
| `timestamp` | logical time of the simulation cycle + host time as supporting data | event order and staleness can be decided (an old proposal/Observation must show its age) |
| `source` | producer identifier (sensor id / provider id / producing layer / user) | traces who produced this message |
| `confidence` | a `Confidence` value (§10) | the receiver knows the trust level without guessing |
| `provenance` | a `Provenance` value (§11) | the origin path (including the origin joint for values derived from a proposal) |
| `missing` / absence state | a structure that clearly separates present/absent | `Missing` is a legal state, not zero (see §12) |

Three responsibilities this envelope enforces:

1. **Never strip provenance along the way.** A layer that transforms a message (for example Perception combining Observations into a `Belief`) must carry the source provenance into the result, not start over as if it were the producer
2. **Timestamps must be comparable within one task.** Every layer in the same task uses the same time frame (the simulation cycle). Host time is supporting data only. Staleness must never be decided with a different clock
3. **Confidence must have an owner and a stated method of computation.** A floating number that "feels confident" without saying where it came from breaks the contract (see §10)

**Facts this contract stands on:** a value derived from a proposal carries the origin of its source joint throughout (`F64P` provenance in SPEC §6/D21), and a value read back from a joint commanded by AI still carries its original origin (D38.2). The envelope **extends that existing provenance principle** to cover cognitive messages; it does not discard the existing principle.

## 3. `Observation`: what the simulated world reports

| Field | Proposal |
|---|---|
| `sensor` / `joint-read` | name of the sensor or joint read (must match what the `.hun` program declares) |
| `value` | the value in the raw unit the sensor reports + that unit stated explicitly |
| `converted` | the value after unit conversion (if any) with the converter used (`to_rad` etc.) |
| envelope | `timestamp`/`source`/`confidence`/`provenance`/`missing` (§2) |

Contract rules:

- A lost or unreadable sensor → `missing=true` and an empty `value`. Never fill in 0.0
- A raw value out of range, or a converted value outside limits, is still a valid `Observation`. Deciding a reject is the job of `guard` at the destination, not a job for Perception to filter out silently
- A non-finite value must be clearly marked in provenance/confidence and flow on to `guard` to be rejected there (or be branched on with `isfinite()` in the program). Never convert it silently into a finite value

**Fact:** a sensor returns `Value<T>|Missing`, usable in a reflex only under `present()`; unit conversion accepts only the exact source unit (SPEC §3–§4, D35.4) · **Proposal:** grouping several Observations into a scene/event and per-sensor confidence

## 4. `Belief`: the system's current belief

A `Belief` is a provisional conclusion that Reasoning/Memory currently holds about the world (for example "the box is 0.06m above the floor", "the elbow joint is at the edge of its limits").

| Field | Proposal |
|---|---|
| `subject` | what the belief is about (joint/object/task condition) |
| `claim` | the believed value or condition, with unit |
| `based_on` | a list of supporting `MemoryRef`/`Observation` (traceable) |
| envelope | §2; in particular `confidence` must come from a stated method |

Contract rules:

- A `Belief` with no `based_on` at all must have the lowest defined `confidence` and be marked as a model assumption, not a fact from a sensor
- Two contradictory `Belief`s may coexist under this contract (both kept, each with its own provenance). Deciding which wins is Reasoning's job, with the reason recorded. The loser is never deleted silently
- A `Belief` can expire by `timestamp`: an old Belief that has not been reconfirmed must lose confidence or become an assumption. It must never be treated as fresh forever (the counterpart of N2 stale proposals on the command side)

**Fact:** there is no `Belief` type in the language today; what exists is the current value of a joint read under `present(<joint>)` and `Session` state (SPEC §4, D35.5/D40) · **Proposal:** the whole `Belief` is a message layer outside the language

## 5. `MemoryRef`: a pointer back to a record

A `MemoryRef` is not the memory itself. It is a **receipt** that points to which record a conclusion came from, so it can be rerun/audited.

| Field | Proposal |
|---|---|
| `record_id` | record identifier (Observation/run result/task figure) |
| `kind` | the kind of record it points to |
| `digest` | a fingerprint of the record (to confirm it was not edited afterwards in a measurement set) |
| envelope | `source`=`memory`/the source record, `timestamp` of the recording |

Contract rules:

- Every `Belief`/`Goal`/`Plan` that refers to the past must do so through at least one `MemoryRef` (or state clearly that it refers to no past)
- Records a `MemoryRef` points to in a measurement set must be freezable by sha256 under harness v3 (D44). Pointing to something that can be freely edited afterwards breaks the measurement contract
- A `MemoryRef` pointing to a deleted/expired record must answer "missing" explicitly (Missing on the memory side), not point to some other similar value

**Fact:** the auditable records today are run results (`motors_exact`/`reject_reasons`/`hold` in `--json`, D41) and the state in `Session`. Long-term retrievable storage is a **proposal** (see assumptions A-2/A-4 in INTERFACES §12)

### 5.1 The 5 kinds of memory in this contract (proposal: measurable behaviour, not a claim about human psychology)

The verification for this work requires the contract to cover **5 kinds of memory**. This table separates the role and observable criteria of each kind without claiming more than the existing mechanisms:

| # | Kind (proposal) | What it stores | How it ties to what exists | Observable criteria (measurable) |
|---|---|---|---|---|
| 1 | **Working / Session State** | current cycle state across steps: motors, anchor/path travel, hold, origin, spent/proposals | `Session` (D40): **fact** | M6's M1/M2/M4: no reset across steps, a wrong seed fails at open, locked after a trap |
| 2 | **Sensory Buffer** | the latest Observation per sensor/joint read, with timestamp | current `sense`/`present()` (SPEC §4): half fact; a grouped buffer is a proposal | P3/P5: missing/never guarded = Missing, present/else can be told apart, no invented zero |
| 3 | **Episodic Run Log** | a record per episode/run: Observation, `motors_exact`, `reject_reasons`, `hold`, task figures | `--json` schema v1 (D41): fact for a single run; retrieval across runs is a proposal | rerunning the same episode gives the same figures; a `MemoryRef` points to a record that can be frozen by sha256 |
| 4 | **Semantic / Rule Memory** | general rules/facts extracted from several episodes (for example "this kind of waypoint is often rejected for rate reasons") with their source | no mechanism in the repo: **entirely a proposal** | every rule has a `MemoryRef` back to its source episodes + is measured on held-out data to check whether it helps as claimed |
| 5 | **Procedural / Policy Memory** | repeatable procedures/policies (planner templates, Router weights, Learning parameters) | the existing `AiProvider`/adapter is the seam; the content is a proposal | change the policy and measure the difference on held-out data with the same budget; never overwrite safety state |

Shared rules for all 5 kinds: every kind reads/writes through the envelope (§2) and the one-direction rule of INTERFACES §8. Kinds 4–5 can read only from records (kind 3) and can write only as new messages. No kind of memory writes motors/`Session` state directly.

## 6. `Goal`: a measurable goal

| Field | Proposal |
|---|---|
| `statement` | the goal in human/task language (for example "lift the box higher than 0.05m") |
| `success_metric` | the deciding figure fixed before the run + pass/fail condition |
| `expected_rejects` | cases expected to reject/trap/compile_error, with the evidence that must appear |
| envelope | `source` must state that the goal came from the user/task, not something the model guessed |

Contract rules:

- A `Goal` without a `success_metric` fixed before seeing results breaks the measurement contract (equivalent to "adjusting the criteria after the run", which M6 L1 forbids)
- A goal can change mid-task only by creating a new `Goal` with new provenance. The deciding figures of an existing `Goal` must never be edited afterwards within the same measurement set

**Fact:** today "goals" live in the task statement and the demo's simulation figures (for example `cube_lift`); they are not a type in the language. `Goal` is a message-layer proposal

## 7. `Plan`: a plan as a checkable sequence

| Field | Proposal |
|---|---|
| `goal_ref` | the `MemoryRef`/`Goal` this plan is responsible for |
| `waypoints` | sequence of steps: target joint, target value (or condition), unit, success/failure condition per step |
| `fallbacks` | behaviour when a step is rejected: stop+HOLD / skip to a given step / request a new plan; must be stated in advance |
| envelope | §2; every waypoint traces back to the `Goal` and `Belief` used for the decision |

Contract rules:

- A plan without stated `fallbacks` is incomplete under the contract. The default behaviour without a fallback is to stop with HOLD/a reason, not to keep guessing values
- Waypoints that need one AI value at several points: the contract requires Planning to compute the final value before a single `set`, or to request a new proposal per cycle (consume-once, D42). Never design a plan that assumes the same episode can be `guard`ed several times
- A plan with some steps rejected is not a contract failure. A failure is a plan that moves the motors without passing `guard` or without evidence of the reason (M6 L2)

**Fact:** the "plan" that really exists is the waypoint sequence in the demo/`.hun` programs that think proposes as a proposal each cycle (M6 §4). `Plan` is a proposal to group waypoints into one message

## 8. `ActionProposal`: a command proposal per joint per cycle

This is the only type that **touches the edge of the real brain**, and the point where this contract is most directly tied to existing mechanisms.

| Field | Proposal | How it ties to what exists |
|---|---|---|
| `joint` | target joint (the name declared in `.hun`) | origin binding: this value is bound to one joint (Invariant 2) |
| `value` / `prompt` | a scalar in the joint's unit (after adapter decode) or the raw prompt before decode | `ai_kv` mode/provider returns `Some(f64)` in the joint's unit (D25) |
| `episode` | identifier for the single use of this proposal | consume-once/spent-episode (D42): reuse in the same episode = reject |
| envelope | `source`=provider id, `confidence`, cycle `timestamp`, `provenance` including origin | `Untrusted<T>` carries provenance until `unwrap_untrusted` (SPEC §6) |

Contract rules (all inherited from what exists; none are new rules):

1. This value is `Untrusted` until the `unwrap_untrusted` point in a reflex. Earlier layers (Router/Provider/Planning) must not compute further with the raw value as if it were trustworthy (range comparison is allowed only **after** unwrap, D35.2)
2. `None`/no answer = `Missing`, not `value=0.0` (D17)
3. Crossing joints breaks the contract and must end as a compile error or a cross-joint reject with a hint, through the existing path (D21)
4. Reusing the same episode = spent-episode reject with a hint on how to fix it (D42), never a silent success
5. The final value that reaches the motors is what `guard` approved and recorded in `motors_exact`. If it differs from what was proposed, `reject_reasons` must explain it; the value is never edited silently in between

**Further proposal:** a `budget` field (cycle time budget/number of attempts a provider may take per proposal) so that `think` overruns are counted and reported within bounds. This is a proposal; it is not in the current trait

## 9. General rules for provenance across types (proposal extending what exists)

| Situation | Rule |
|---|---|
| Observation → Belief | `Belief.provenance` must include the `source` of every source Observation cited in `based_on` |
| Belief/MemoryRef → Goal/Plan | goals and plans must link back with a `MemoryRef` to the Belief/record used for the decision |
| Plan → ActionProposal | every proposal must state the waypoint it came from (`Plan` ref) so a reject can be traced back to the plan |
| ActionProposal → motors | the final checkable path is `motors_exact` + `reject_reasons` + origin at runtime. Never claim that a rejected proposal "almost commanded" |

**Fact:** provenance at the level of joint origin/cross-joint reject already exists (D21/D38). Provenance at the message level (who proposed, which plan, what confidence) is a proposal that has to travel with the message; it is not a language feature

## 10. `Confidence`: confidence with a definition

`Confidence` is **a component of the envelope** (§2), not an independent message wrapped again, and not a floating number. It is a structure with an owner and a method of computation, embedded in the main message that carries it:

| Field | Proposal |
|---|---|
| `value` | a score within the range defined for that task (the task must state the scale before measuring) |
| `method` | how it is computed (for example the distance between two sensors, a weighted sum of evidence, consistency across repeated runs) |
| `calibration_ref` | a reference to the measurement set that calibrates this score (if any). A score with no calibration must be labelled as never calibrated |
| envelope | producer and time of computation |

Contract rules:

- High or low `Confidence` is never a reason to bypass `guard`. High confidence does not let a wrong-unit value pass, and low confidence does not turn a rejected value into a pass
- Using confidence to **choose** which proposal to send (before guard) is allowed and should be measured separately. Using it to **exempt** a value from guard's checks is not allowed
- If there is no stated method of computation, put in a `value` that directly says unknown (Missing on the confidence side) rather than a guessed number

**Fact:** today the language has `isfinite()` and `guarded_ok()` as two-valued observation channels; there is no continuous confidence type · **Assumption:** the first task to use confidence must define the scale and calibration method before measuring, not borrow numbers from an off-the-shelf model without a calibration_ref

## 11. `Provenance`: an auditable origin path

`Provenance` is **a component of the envelope** (§2), not an independent message wrapped again. The table below only defines the fields of this component:

| Field | Proposal |
|---|---|
| `origin` | the very first producer (sensor id / provider id / user / trained model with version) |
| `chain` | the sequence of layers the message passed through (for example `Observation → Belief → Plan → ActionProposal`) |
| `joint_origin` | for values derived from a proposal: the source joint (tied directly to the real D21) |
| `episode` | for a proposal: the single-use identifier (tied directly to D42) |
| `seen_in_run` | a reference to the run result proving this message occurred (when available) |

Contract rule: provenance with a gap in the middle (a chain that skips a layer without a record) must be marked incomplete. Such a message can still be passed along in the simulated system for experiments, but it must **not** count as evidence for passing any criterion until the chain is complete.

## 12. `Missing`: shared rules for every type

1. Every type has an absence state clearly separate from "zero" in its format (present/absent or a union type). Absence must never be encoded as `0`/`null` that could be read further as a real value
2. The receiver must be able to branch on present/absent from the message itself without asking the sender (the equivalent of `present()` in the language)
3. A message that goes missing mid-chain (for example a Belief citing a MemoryRef that is missing) must stay as Missing with the provenance of where it went missing. It must never be deleted silently as if it had never been cited
4. In a measurement set, expected `Missing` cases must be fixed as checkable outcomes (equivalent to the P3/Missing case), not covered only by passing cases

**Fact:** this principle is Invariants 6–7 and the existing `Value<T>|Missing`/`Untrusted` behaviour. This contract extends it to cover all six main message types (including the Missing field in the Confidence/Provenance envelope)

## 13. Ties to existing mechanisms (traceability summary)

| Real mechanism | Tied to which type | Status |
|---|---|---|
| `AiProvider.propose(joint, prompt) -> Option<f64>` (D25) | `ActionProposal` (the `Some`/`None` result) | fact: the seam exists, real providers live outside the repo |
| `Untrusted<T>` + `unwrap_untrusted` + origin (D21/D24/D38) | `ActionProposal` → reflex | fact |
| `guard` / `Guarded<T>` / `reject_reasons` / `motors_exact` (SPEC §6, D41) | the result of an `ActionProposal` | fact |
| `Session` + seed/anchor/origin/spent (D40/D42) | `MemoryRef` (short term) + envelope timestamp/episode | fact (the anchoring part) / proposal (the long-term part) |
| `Value<T>\|Missing` + `present()` (SPEC §4) | `Observation` and the absence state of every type | fact |
| `guarded_ok()` / `overruns()` (D18/D19) | input to the Self Model (proposal) | fact (observation channel) |
| tensor/waypoint index types in the language | — | **do not exist yet** (MODEL_PATH stage 2 is a draft); this Data Contract does not assume they exist |

---

*This file is a Phase 0b companion (docs only). Every type is a proposal, not existing syntax/code, and has no effect until the owner approves it with a record in `DECISIONS.md` following the repo process.*
