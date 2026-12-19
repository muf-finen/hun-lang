# HUN Android Cognitive Architecture — a cognitive brain architecture for a simulated humanoid robot

Status: **architecture document (Phase 0b, docs only); no code yet, no product behaviour change**
Branch/base: the original document was on `hermes/phase0b-architecture` from `hermes/long-term@f663c62` (v0.6.2, D47); the combined set is now on `main` through PR #29 (merge `d0c6115`). Typos were fixed in Phase 0d on branch `hermes/phase0d-modelpath` [information as of reading: check the current branch with git branch --show-current] · Date: 2026-12-16

> **Key definition, read this first:** in this document "Android" means **a humanoid robot in simulation** whose behaviour is comparable to the android characters in *Detroit: Become Human* in terms of **measurable behaviour** (perceive → decide → move → learn/remember). It is **not** Android OS, not a mobile app, and not a phone operating system. This document has nothing on JNI/Kotlin/Gradle/NDK/Doze except one paragraph in the "Out of scope" section (§11), per the Phase 0b work order

This document lays out a 7-layer architecture around the existing HUN brain, using the facts from part 1 of `docs/PHASE0_AUDIT_ANDROID_RFC.md` (audited at `hermes/long-term@f663c62`) and the criteria already approved/drafted in `docs/M6_MEASUREMENT_CRITERIA.md` (approved by the owner, D46) and `docs/MODEL_PATH_CRITERIA.md` (5-stage draft awaiting owner approval, D47). It does not repeat the audit and does not claim abilities that have no code yet.

---

## Overview in 30 seconds

The existing HUN is a brain language that has proved that **every motor command goes through `guard()` on one path**, and that AI results are `Untrusted` and cannot cross into the motors (`AGENTS.md` invariants 1–8, `SPEC.md` §6, `SAFETY_CONTRACT.md` S1–S15). This architecture **does not change the language, guard or the invariants**. It surrounds the existing brain with perception/memory/planning/learning layers and a **Hybrid Adapter** that connects external models through the existing proposal slot, so the model provider can change without editing the brain. The long-term goal is a simulated humanoid that can run the loop "see → think → move → remember → improve", with a single safety gate (`guard`) and measurement evidence for every layer using the frozen harness v3.

Real status today (VERIFIED in Phase 0 audit part 1): there is an interpreter + HIR gate + `Session` + transpiler slice 1 + C ABI + `AiProvider` trait (D25). There is **no** M6 perception/memory/planning code, no tensor/autodiff/GPU/world-model, no full humanoid, and no integrated model of any kind. This document is therefore an **architecture plan + measurement criteria**, not a capability report.

---

## 1. Non-negotiable principles (binding on every layer)

These principles are inherited directly from `AGENTS.md`, `SPEC.md`, `SAFETY_CONTRACT.md` and the M6/model-path criteria. This architecture must not weaken them, and this document must not be used as an excuse to relax any rule.

1. **There is one path to the motors:** `propose (think, AI) -> present(...) -> unwrap_untrusted -> guard(x, joint) -> set joint`, and for ordinary values `-> guard(x, joint) -> set joint`. Every layer (perception/memory/planning/learning/adapter) must go through this path, with no exception (Invariants 1–3, M6 §1, MODEL_PATH §1)
2. **AI is always `Untrusted`:** a value from an external model (whether LLM, world-model, JEPA or a formula planner) can enter a program only as a proposal bound to its source joint (`F64P` origin). It must not be computed/compared/`set` before `unwrap_untrusted`; crossing joints = compile error (with runtime reject as the backstop)
3. **`think` must not drive motors:** `think` and every function it calls, at any depth, must not `set`/`sense`/`ai` in the wrong context. The HIR effect check catches this both directly and through call chains (Invariant 4, S7)
4. **`present()` covers every value that may be missing:** a lost sensor, a proposal with no value, a joint's current value before its first successful guard, memory with no value: all are `Missing`, usable only under `present()`, and must never be silently replaced with `0.0` or a value from the host (Invariants 6–7, D17)
5. **Consume-once is not relaxed:** one episode from `unwrap_untrusted` can command a motor once per proposal. Reuse = reject with the spent-episode reason and a hint (D42). A planning layer that needs several waypoints from one AI value must request a new proposal per cycle or compute the final value before a single `set`. The proposal to relax this rule (D42) awaits the owner; this architecture must not relax it on its own
6. **No silent fallback / fail-closed:** a missing, malformed, out-of-range, non-finite, wrong-unit, over-rate or cross-origin value ends as `compile_error` / `reject` (+ a reason in `reject_reasons`) / `trap`+HOLD with evidence. It is never clipped and never substituted
7. **Stop = HOLD, not cutting power:** `hold: keep` (the default) keeps the last guard-approved command; `hold: zero` sets 0 only for joints without `ratelimits` (a joint with ratelimits always keeps the last guard-approved value, because setting 0 on its own could jump past the rate ceiling; D39/S12)
8. **Simulation only:** this work runs only in simulation or in a recordable host stub. There is no real hardware, and no e-stop/watchdog/torque limit in the repo can replace real equipment (N4, `AGENTS.md` "Never: Real robot hardware")
9. **Measure before claiming:** every capability must be measured with an unseen set + harness v3 frozen (sha256) per M6 §0/D44. The harness must not be edited after seeing the results of the set being measured (an edit spoils the set; create a new one), and no claim of "equal to or better than" any baseline may be made without reproducible figures under the same criteria/budget
10. **Existing valid programs must work as before** (Invariant 8). A user-visible behaviour change must be a new SPEC version + a DECISIONS entry, not a silent change made in this architecture

---

## 2. The existing brain this architecture stands on (exists, VERIFIED)

| Part | Evidence | Role in the new architecture |
|---|---|---|
| Lexer/Parser/Checker + a single HIR gate | `src/lexer.rs`, `src/parser.rs`, `src/checker.rs`, `src/hir.rs` (Phase 0 §1.2: 8,847 lines in total) | compiles through one gate; a program that fails the HIR gate is not run |
| Interpreter (`Interp`) | `checker.rs` (`Interp::run_round`/`run_main`) | the reference runner for the language's semantics |
| `Session` (stateful) | `src/lib.rs` `Session::open/step/motors/close`; C ABI `hun_session_*` (`src/ffi.rs`, `include/hun.h`) | holds safety state across cycles: motors, rate anchor/path travel, hold, origins, proposals, counters. It is **the only path** that can persist safety state across steps |
| Stateless entry (`run_source`/`hun_run_json`) | `SAFETY_CONTRACT.md` N8 | must not be used as a rate boundary across calls (it starts cold every time = a free first move every time) |
| `AiProvider` trait (D25) | `checker.rs:785` `propose(&mut self, joint, prompt) -> Option<f64>`; blanket impl for closures | **the single seam** for external models today. It returns `Some(f64)` = an `Untrusted` proposal, `None` = `Missing` |
| Units as types + converters | `SPEC.md` §3 (rad/m/s/N/kg/J etc.; `deg`/`mm` are separate types, converted only through `to_rad/to_m/to_deg/to_mm`, D35.4) | prevents unit confusion at compile time; very important when perception feeds in mixed units |
| Observability | `guarded_ok(joint)` (D18), `overruns()` (D19), `motors_exact` + `reject_reasons` in `--json` (D41) | read-only observation channels that every upper layer uses to decide/report without writing state |
| Transpiler M5 slice 1 | `src/codegen.rs` `.hun → Rust` (std only, no LLVM) | the compiled path that must match the interpreter byte-identically on the 178-program corpus (S14). Not part of the cognitive stack in the first phase, but evidence that semantics do not drift |

Inherited limitations that this architecture **accepts and does not silently change**:

- Deadlines are wall-clock, measured and reported, not hard real-time (N4/D6); 10 consecutive reflex overruns → trap+HOLD, think overruns are only counted and do not trap (D16)
- The first move of a joint that has never been commanded is not subject to `ratelimits` (N1), so sensible `limits` must always be declared
- Indexing `name[i]` is not available yet (the lexer rejects `[` `]`, fail-closed, N6), so tensors/index access in the language are new work (MODEL_PATH stage 2), not something that exists
- A host in the same process is trusted at the API level and is not a sandbox (N3). The contract is "no shortcut in the public API", not confinement of hostile host code
- There is no key/HTTP/model library in the repo (N7). Every external model is host/adapter code outside the language core

---

## 3. Overview of the 7 layers (Hybrid Cognitive Stack)

```
                        ┌──────────────────────────────────────────────┐
  user command / task  ─▶│ 7. Interaction & Task Interface            │
  report (read-only)     │   (print from guarded_ok / motors_exact only)│
                        └──────────────┬───────────────────────────────┘
                                       │ the task as measurable steps
                        ┌──────────────▼───────────────────────────────┐
                        │ 6. Learning & Adaptation (off the motor path)│
                        │   train/tune models in the adapter/world-model│
                        │   training output leaves only as new proposals│
                        └──────────────▲───────────────────────────────┘
                                       │ proposal (Untrusted)
                        ┌──────────────┴───────────────────────────────┐
                        │ 5. Hybrid Adapter (swappable provider)       │
                        │   AiProvider impl: LLM / JEPA / WorldModel / │
                        │   formula planner / stub, swapped w/o brain edits│
                        └──────────────▲───────────────────────────────┘
                                       │ propose <joint> = ai("...")
              ╔═══════════════════════════════════════════════════════╗
              ║ 4. The existing HUN brain (think → reflex → main)     ║
              ║   think: propose only · reflex: present→guard→set     ║
              ║   Session: motors/anchor/hold/origin/spent across steps║
              ╚═══╤═══════════════════════════════╤═══════════════════╝
                  │ sense (reflex only)           │ guard→set (one path)
        ┌─────────▼───────────┐       ┌───────────▼──────────────────┐
        │ 3. Memory           │       │ 2. Perception                │
        │ Session state +     │◀──────│ sensors (Value|Missing)      │
        │ read-back + origin  │present│ unit conversion · finite check│
        │ + host seed (D40)   │       │                              │
        └─────────────────────┘       └───────────▲──────────────────┘
                                                  │ simulated sensors/stub
                        ┌─────────────────────────┴──────────────────┐
                        │ 1. Simulation World (MuJoCo / stub)        │
                        │   simulated humanoid body · sensor→joint   │
                        │   mapping · task figures (cube_lift etc.)  │
                        └──────────────────────────────────────────────┘

  Across every layer: Harness v3 (sha256 freeze) · exact motors_exact · reject_reasons/hold
                      silent_wrong must = 0 · every motor traceable to guard
```

| Layer | Name | Exists already? | What it does in this architecture |
|---|---|---|---|
| 1 | Simulation World | **partly**: the MuJoCo picking demo (`demo/mujoco_pick*.py`, `cube_lift` from real runs) | simulated body + sensors + figures that decide the task |
| 2 | Perception | **criteria exist, M6 code does not yet** (M6 §2 P1–P5) | converts/filters sensor signals so the reflex can use them safely |
| 3 | Memory | **mechanism exists** (`Session` D40); M6 memory code (M1–M4) does not yet | remembers state across cycles deterministically + the origin of read-back values |
| 4 | Existing HUN brain | **exists** | `think` proposes, `reflex` commands through guard, `main` runs the loop |
| 5 | Hybrid Adapter | **the seam exists** (`AiProvider` D25); no real provider in the repo yet | connects many kinds of external model, swappable without editing the brain |
| 6 | Learning & Adaptation | **does not exist yet**; this is MODEL_PATH stage 3/5 (draft) | trains a small JEPA/world-model in the adapter, off the motor path |
| 7 | Interaction & Task Interface | **exists as programs** (`print` + `guarded_ok`); no UI yet, and none is needed in the first phase | task statement + results report traceable to guard |

---

## 4. Layer 1 — Simulation World (body and simulated world)

**Duty:** to be the "world" the humanoid lives in: physics, the body (joints/sensors/limits/ratelimits declared in the `.hun` program), deterministic and recordable injection of sensor/AI values, and the figures that decide whether a task succeeded.

**What exists:** the MuJoCo box-picking demo (`demo/mujoco_pick2.py`/`mujoco_pick3.py`, `examples/mujoco_pick*.hun`), where every waypoint goes through `propose -> unwrap -> guard -> set` and `cube_lift` is printed from real runs (Phase 0 §1.7, cited by M6). This is **a prototype simulated task**, not a full humanoid.

**Requirements for this layer in the architecture:**

- every joint/sensor used must be declared in the `.hun` program with its unit and complete `limits` (missing = compile error per SPEC §2). The simulated world must not create joints the language does not know about
- injected sensor values must have their seed/simulation parameters recorded and be reproducible with a single command (the same principle as MODEL_PATH stage 5)
- task-deciding figures (for example `cube_lift > 0.05m`) must be fixed **before** seeing results. Criteria must not be adjusted after the run (M6 L1)
- this world must never write motors directly. It only reads the guard-approved `motors_exact` to drive the simulation (mirroring the host side, which only reads snapshots, N3/S10)

**Status:** PARTIALLY VERIFIED. The picking demo really exists and is measurable, but a multi-joint humanoid body (M8 in ROADMAP) has not started, so in this document this layer means a "role", not an existing capability.

---

## 5. Layer 2 — Perception

**Duty:** convert raw signals from the simulated world (degrees, millimetres, missing values, non-finite values) into values the reflex can use, so that wrong-unit conversions/malformed values are caught rather than flowing silently to the motors.

**It uses existing mechanisms and builds no new ones:**

- sensors are read only in `reflex` through `sense <name>`, returning `Value<T>|Missing`, usable only after `present(...)` (`SPEC.md` §4)
- unit conversion has one unit-checked path: `to_rad/to_deg/to_m/to_mm` (D35.4). `deg` is a separate type from `rad`, `mm` separate from `m`. Relabelling a unit instead of converting is wrong from the start and must be caught by a compile error
- `isfinite()` is fail-closed (returns false for NaN/±inf) and can be checked before guard, but it **cannot replace guard**; `set` must still always go through guard (SPEC §3)
- a Missing sensor that the reflex touches = the robot's `hold` behaviour at the end of the cycle (SPEC §11/D26), not an invented `0.0` and not skipping the whole reflex cycle
- a joint's current value is Possibly-Missing before its first successful guard and can be read only under `present(<joint>)` (D35.5, P5)

**Measurement criteria (inherited from M6 §2; no new criteria are set in this document):** P1 unit conversion within limits gives exact `motors_exact` · P2 out of limits from a sensor = `reject` (the motor does not move that cycle + hold), not a clip/trap · P3 a lost sensor can be split into present/else from run results, no invented zero · P4 non-finite has no way to reach a motor · P5 using Missing directly = `compile_error`. Immediate fail on even one `silent_wrong` case, or if a wrong-unit/cross-joint value can reach a motor

**Gap to accept:** "smart" perception (vision, object recognition, noise separation) **does not exist in the code yet**. It is M6 code work, one slice at a time after the criteria were approved (D46 allows planning, but no claim that M6 passes its criteria until it is measured with a real set per M6 §5).

---

## 6. Layer 3 — Memory (state memory)

**Duty:** remember state across control cycles deterministically, so that safety state (rate, origin, already used) does not silently reset on every call. Read this definition as in M6 §3: "memory" in this work means **state that the program/session remembers across cycles deterministically** (host seed, session state, read-back values). It is not a claim to have a general memory model (human-style episodic/semantic memory does not exist and is not claimed in this document).

**Existing mechanisms used directly:**

- `Session` (`lib.rs:334`): opened+compiled once, holds a single `Interp` in a worker thread; the state motors/anchor/path-travel/hold/motor_origin/spent/proposals persists across `step()`; the seed of a joint with `ratelimits` must be finite + within limits from open (missing = rejected, never assumed 0; D40/D42); after a trap it locks and returns the snapshot at the trap without moving the motors
- a value read back from a joint carries its original AI origin (D38.2): after commanding with AI, it cannot be read and used to drive another joint (compile error on the clear path, reject at runtime)
- stateless `hun_run_json`/`run_source` must not be used as a rate boundary across calls (N8). Every cognitive program that needs to remember rate/origin must run through `Session`

**Measurement criteria (inherited from M6 §3):** M1 state across steps (going over the ratelimit across cycles is rejected) · M2 a wrong seed is rejected at open (Rust + C ABI `NULL`) · M3 read-back + origin cannot cross joints · M4 trap then lock with a HOLD signal. Immediate fail if rate/origin state silently resets across steps, a seed outside limits opens successfully, or motors can still be commanded after a trap

**New things this layer will need in the future (none exist yet; do not claim them):** long-term memory that records/retrieves experience (a trajectory bank, lessons from rejected cycles) will live **off** the motor path: readable as sensors/ordinary values that still have to pass `guard`, writable only from recorded data (motors_exact/reject_reasons/hold). It must never overwrite session state directly, because that would silently reset safety state.

---

## 7. Layer 4 — The existing HUN brain (think / reflex / main)

This is the proven core and is **not redesigned** in Phase 0b. This architecture only defines its role in the cognitive loop:

- **`main`:** runs once before the loop starts and prepares the initial state (including the seed, which must come from real state when using `Session`)
- **`think` (slow brain):** receives the task, computes/plans, and has one way to propose commands: `propose <joint> = ai("...")`. It must not `set`/`sense` directly or through user functions at any depth (HIR catches the whole call chain). The think deadline is measured and overruns are counted, but it does not trap (D16): think may be slow, but it cannot bypass guard
- **`reflex` (fast brain):** the control loop with a deadline as its mandatory first statement (`deadline 0.002s` as the prototype). It reads sensors and proposals under `present()`, unwraps with `unwrap_untrusted` when needed, and then only `set = guard(...)`. It must not call think/ai or unbounded loops (SPEC §5)
- **The return values of reflex/think are not motor commands.** They are only discardable check values. Motors move only through a `set` that has passed guard
- **Planning in the sense of this work** (M6 §4): a sequence of waypoints that think proposes as proposals for the reflex to command through guard one cycle at a time. It is not a claim of general intelligence. L1 several waypoints pass guard at every point and the task succeeds on simulation figures fixed in advance · L2 a wrong waypoint is rejected with HOLD/log · L3 several points from one AI value = spent-episode, directly · L4 think cannot drive motors (compile_error in every case)

This loop is why the whole cognitive stack is structurally safe: whatever perception sends and however wrong a model in the adapter answers, the final value that reaches a motor must pass `guard`, which rechecks finite+unit+limits+rate+origin at every `set`.

---

## 8. Layer 5 — Hybrid Adapter (external models, swappable without editing the brain)

This is the layer the Phase 0b work order stresses most: **Hybrid** means the HUN brain stays the same and is tied to external models only through an adapter plugged into the existing `AiProvider` seam (D25). The provider can change without editing the `.hun` program, `think`/`reflex` or `guard`.

### 8.1 The adapter contract (all 5 points fixed)

1. **Input:** `(joint, prompt)` for each `propose <joint> = ai("...")` actually executed in that cycle. The adapter is called once per proposal; there are no hidden calls behind the scenes
2. **The output has only two values:** `Some(f64)` (in the target joint's unit) → enters the program as an `Untrusted` proposal; `None` → `Missing` (no proposal). It must **never** return `0.0` in place of "no answer" (that cannot be told apart from a real answer of zero; D17)
3. **No motor write channel:** the adapter cannot write `motors`/`hold`/`origin`/internal `Session` state directly (there is no API for it; S10). A malformed/out-of-range/non-finite return value is rejected at `guard` like any other AI value (proven in the test `ai_provider_answers_through_proposal_path_only`)
4. **The host owns the model:** any model/key/HTTP/library lives outside this repo. Real provider code belongs to the host (D25). The repo has only the trait + a stub/`ai:<joint>` channel for testing
5. **Threads and host safety:** the provider runs on the same worker thread as the interpreter (`Session`'s 64 MiB stack), must be `Send` and must not panic (the contract in the trait's doc). A provider that panics or hangs is a host bug, not a way around guard

### 8.2 Providers in architectural terms: swappable, same contract

| Provider | What it is | When to use it | Limitations to accept |
|---|---|---|---|
| **Stub / closed formula** | computes expected values in closed form, or fixed values set in the task | testing the harness/FFI path separately from model quality (MODEL_PATH stage 1) | not "AI"; it decides whether the value pipeline is correct, not how smart anything is |
| **Formula planner (classical)** | a rule-based/geometric planner written by the program author | a reproducible baseline where every decision can be explained (the reference prototype for MODEL_PATH stage 5) | covers limited tasks; must be rewritten when the world changes |
| **Exported model (external)** | a model trained outside HUN and exported as a weights file; the host runs it and returns a scalar per joint | an off-the-shelf model you want to try without changing the language (MODEL_PATH stage 1, draft) | the value enters guard bit-exactly after decoding to f64; model quality is separate from pipeline correctness |
| **JEPA / world-model in the adapter** | a model predicting embeddings/future state, run in the simulation host, proposing waypoints through `ai()` | multi-step tasks that need to predict the effect of actions (MODEL_PATH stage 3/5, draft) | must pass its stage criteria before moving to the next stage; no claim of beating PyTorch/JEPA without reproducible results on an unseen set |
| **LLM through the host** | a language model the host calls itself (outside the repo; no key/HTTP here) | tasks stated in language that need commands interpreted | answers only as a scalar per joint; can be slow/expensive/nondeterministic. `think` overruns are counted separately, and `Missing`/`reject` are normal measurable behaviour, not exceptions |

In practice, swapping the provider means: the host builds a different `AiProvider` impl and plugs it into `run_source_with_provider` (stateless mode for testing) or binds it to the `Session` of the test cycle. **The same `.hun` program** must give the same result when the stub returns the same value, whatever the real provider is. That is the smoke test that must exist before claiming plug-compatibility.

### 8.3 Evolution towards model-capable HUN (a reference, not an order to start work)

The 5-stage path in `docs/MODEL_PATH_CRITERIA.md` (draft awaiting the owner) fits the Hybrid Adapter well: stage 1 (an exported model through FFI with results passing guard) = an external-provider adapter · stage 2 (tensors with shape/unit checked at compile time), stage 3 (autodiff + a small JEPA in HUN) and stage 4 (GPU kernels) extend the **language/runtime**, not the adapter. This document starts none of them, and no stage may move on until the previous one passes its criteria (`silent_wrong = 0` + frozen before seeing results) · stage 5 (a world model in simulation sending proposals through `ai()`) is an adapter that runs in simulation and proposes continuous waypoints. It is the architectural end point of layers 5+6, not the current state.

---

## 9. Layer 6 — Learning & Adaptation (always off the motor path)

**Duty:** make behaviour improve across cycles/tasks, with no way for training to shortcut to the motors.

**Fixed principles:**

- training (gradients, JEPA loss, tuning planner parameters) happens **outside** the reflex loop and **does not touch the motors during training**. Its output leaves as a model/table/values that the adapter uses to propose the next cycle's proposals only, and then goes back through the existing path `propose -> present -> unwrap -> guard -> set` (MODEL_PATH stage 3 Guard)
- training data comes from auditable records (`motors_exact`, `reject_reasons`, `hold`, simulation figures), not from guessed internal state, and training/test sets must be separate with seeds recorded (MODEL_PATH stage 3)
- improvement criteria must be fixed as figures before training (for example loss ≤ reference × a factor agreed in advance). They must never be set afterwards to make itself pass, and there must be no claim of beating PyTorch/JEPA/NumPy without reproducible results on an unseen set with the same budget
- learning that proposes changing `SPEC`/`guard`/consume-once to make training easier needs a separate DECISIONS entry approved by the owner; it is not a by-product of this layer

**Status:** NOT IMPLEMENTED. There is no autodiff/JEPA/training loop in the repo. This document only sets where it must live and the criteria it must pass when it arrives.

---

## 10. Layer 7 — Interaction & Task Interface (tasks and reports)

**Duty:** receive a task (for example "pick up the box"), turn it into a measurable loop, and report results that can be traced back to guard.

- a task must state its deciding figures before the run (for example `cube_lift > 0.05m` as in the existing demo), and cases expected to reject/trap/compile_error must have their outcome+evidence fixed before seeing results (M6 §5). Never print a floating token such as `OK` after `set` without reading `guarded_ok` (the correct pattern is in SPEC §6/B93)
- the minimum report every task must give: `outcome` + exit code (ok=0, compile_error=2, reject=3, trap=4) + `motors_exact` + `reject_reasons` + `hold` when present + task figures from the simulation. Tokens/total scores are reported separately and are not the only pass criterion (M6 §0 item 3)
- no UI is required in this phase. `print` from the program and JSON schema v1 are enough for simulated tasks and measurement. Any screen framework belongs to the host outside the language core and must not have buttons/shortcuts that write motors without going through `guard`

---

## 11. Out of scope

This section is the only paragraph in which this document discusses the technical world outside simulation. Making this brain run on the real Android OS (the phone operating system), which means connecting source code to that operating system through platform-specific mechanisms such as JNI, Kotlin/Java, Gradle, the Android NDK and handling the operating system's lifecycle/power policies (such as Doze), **is deliberately removed from this architecture document** and moved to the original part 2 of `docs/PHASE0_AUDIT_ANDROID_RFC.md`, which is a separate record and not part of the design of this cognitive architecture. Removing it does not mean that topic matters less. It means it is a different piece of work, a different repo-level concern and a different set of pass criteria. Readers interested in that topic should read the Phase 0 file directly, and this document must never be cited as evidence that that path has been designed or approved.

Beyond that, the following are out of scope with force on every layer: real hardware of any kind, an e-stop/watchdog/torque limit inside the repo (external equipment is mandatory when there is hardware; N4), relaxing consume-once/deadline/guard in any way without a separate DECISIONS entry, multiple robots in one program (N7), letting a `.hun` program call C libraries itself (not in the SPEC yet; a current limitation, not a gap to fill silently), and off-the-shelf models/keys/HTTP inside the repo (N7).

---

## 12. Overall measurement criteria for the architecture (inherited; no new criteria on top of the existing ones)

This document creates no new set of pass criteria. It ties all 7 layers of the cognitive stack to two existing documents:

1. **M6 (`docs/M6_MEASUREMENT_CRITERIA.md`, approved D46):** the overall pass criteria in §5: a real unseen set covering P1–P5/M1–M4/L1–L4 · `silent_wrong = 0` in every layer · `early_stop_hold` counted separately as fixed · mutations in the harness caught 100% before measuring (selftest rc=0) · every motor that moves can be traced to that joint's `guard`. A single guard bypass = immediate fail, however many other cases pass
2. **Model-path (`docs/MODEL_PATH_CRITERIA.md`, draft awaiting the owner):** no stage may claim to beat or match PyTorch/JEPA/NumPy/a GPU library without reproducible results on an unseen set under the same criteria and budget · no moving to the next stage until the previous one passes · simulation only
3. **Shared measurement principles:** harness v3 freeze (D44): a clear per-case input-name table with no regex guessing of names, `motors_exact` compared at full precision, at least one real injection case per task, results split `correct_first/silent_wrong/caught_wrong/early_stop_hold` + tokens, and editing the harness after seeing results spoils the set

A future claim that the cognitive architecture "works" can therefore mean only one of two things: (a) passing criterion 1 on a new real set frozen before the author sees it, or (b) showing raw figures reproducible with a single command, naming tools/versions/seeds. Phrases like "probably smart" or "probably close to Detroit" cannot be used as evidence.

---

## 13. Step-by-step plan (proposed; not started in Phase 0b)

Ordered by risk and dependency. A step whose criteria have not passed must not be skipped:

| Step | Work | Exit gate |
|---|---|---|
| 0 | this document passes the owner's review + a DECISIONS record (D48) with sha256 | the document takes effect only when the owner approves it; until then step 1 code must not start |
| 1 | M6 perception slice (P1–P5), one small piece at a time, always a RED test first | the measurement set per M6 §2 passes exactly, `silent_wrong=0`, gate+CI green |
| 2 | M6 memory slice (M1–M4) on the existing `Session` | M1–M4 all pass, a wrong seed fails at open |
| 3 | M6 planning slice (L1–L4) with a stub provider first | L1 the task succeeds on the fixed simulation figures, L2/L3/L4 match the criteria exactly |
| 4 | first Hybrid Adapter: an external provider + a stub swapped back and forth with the same `.hun` program | the same program gives the same result when the stub returns the same value for every provider; out-of-limit/None values are rejected/Missing with a reason |
| 5 | the real M6 measurement set (the creator has not seen this SPEC, frozen before the author sees it, measured once) | the overall M6 §5 criteria all pass; only then can M6 be claimed as passed |
| 6 | the MODEL_PATH stage the owner approves as the first stage (per MODEL_PATH §8), one stage at a time | each MODEL_PATH stage's criteria pass before moving to the next |

Process note (existing and mandatory): one roadmap item per round: failing test → smallest change → gate → update the changed documents → commit; frozen files (`scripts/gate.cmd`, `safety-tests{,-v2}/`, `tests/`) must not be edited to pass; no release without a user-visible behaviour change

---

## 14. Risks and open questions (UNKNOWN; must be decided before starting the related step)

| Code | Issue | Why it is still open | Decide when |
|---|---|---|---|
| U-1 | which simulated humanoid body/joint set is the first target (a picking arm as in the existing demo, or a full body) | the current demo is a box-picking arm, not a full humanoid (M8 has not started) | before step 1; the owner chooses the simulation scope |
| U-2 | how far "smart" perception goes in the first phase: unit conversion/Missing filtering only, or object recognition from images too | M6 code does not exist yet; the P1–P5 criteria only measure the conversion/safety part | before step 1; the perception scope must not grow silently |
| U-3 | in which phase long-term memory (retrievable experience records) enters the scope of the cognitive stack | `Session` is only short-term state memory; long-term memory is entirely new | after step 2; proposed as a separate slice |
| U-4 | whether the first external provider will be a stub/formula planner or a real exported model | depends on which MODEL_PATH stage the owner approves and on the readiness of models outside the repo | before step 4 |
| U-5 | whether learning starts with a small JEPA in HUN (stage 3) or a world model in the adapter (stage 5) | MODEL_PATH as a whole is a draft awaiting the owner (D47) | when the owner approves MODEL_PATH |
| U-6 | task-specific numeric criteria (for example cube_lift, prediction error, loss) for the real cognitive measurement set | must not be set after seeing results; must be fixed in the measurement set before the author sees the tasks | step 5 (with a set creator who has not seen this document) |

---

## 15. Document status and steps after approval

- This document is an **architecture draft awaiting owner approval**. It takes effect only when the owner approves it and the approval is recorded with sha256 in `DECISIONS.md` (the same process as D45→D46 and D47). Until then, no perception/memory/planning/learning code for the cognitive stack may start beyond what the approved M6 criteria allow for planning
- The correct approval record is a new DECISIONS entry (the latest is currently D48, covering the Phase 0b+0c set merged in PR #29; Phase 0d adds D49 for the new MODEL_PATH draft) that states: the sha256 of the approved document, the approved scope (this architecture only, not MODEL_PATH, which is still a draft), and the condition that this document causes no product behaviour change
- The original Phase 0 document (`docs/PHASE0_AUDIT_ANDROID_RFC.md`) still exists with both parts. Part 1 is used as audit evidence, and part 2 (running on a phone operating system) is a separate record per §11 of this document. This document does not delete, edit or replace that file

---

*Phase 0b draft of 2026-12-16 on `hermes/phase0b-architecture` (base `f663c62`); merged into `main` in PR #29 with typos fixed in Phase 0d. Status: awaiting owner approval. There is no code for this cognitive architecture yet and no product behaviour change from this document.*
