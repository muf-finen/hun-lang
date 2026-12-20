# Phase 0 — Repository Audit + Android Architecture RFC for HUN (docs only)

Status: **Phase 0 document only. No Android code yet, no change to product behavior.**
Branch audited: `hermes/long-term` at `f663c62` (D47) · Version in `Cargo.toml`: `hun-interp 0.6.2`
Audit date: 2026-12-16 · Method: read the actual sources and docs, plus read-only commands (git status, wc, grep, ls). `cargo test`/`gate.cmd` were not re-run in this round.

Evidence cited here uses the same status codes as `forensic-readonly-audit`:

- **VERIFIED**: direct evidence from a file or command checked in this round
- **PARTIALLY VERIFIED**: some evidence; behavior not fully proven
- **UNKNOWN**: not enough evidence; draw no conclusion
- **NOT IMPLEMENTED**: searched, no implementation found

---

## Part 1 — Repository Audit

### 1.1 What HUN is, and the assumed workload

HUN (Thai หุ่น, "robot") is a safety-first programming language for robot/AI brains, built from scratch in Rust (stdlib only, no LLVM). Its core rule is that **every motor command must pass `guard()`**, which checks finite values, units, limits and ratelimits. AI results are `Untrusted` and can only go through `propose → present → unwrap_untrusted → guard → set` (`AGENTS.md` invariants 1–8, `SPEC.md` §6, `SAFETY_CONTRACT.md` S1–S15). **VERIFIED** from `README.md`, `AGENTS.md:13-21`, `SPEC.md` §6/§12.

Workload assumed in this audit: an interpreter on an ordinary host machine (Windows/Linux/macOS) for short control loops in simulation (the MuJoCo demo). Not hard real-time and not real hardware.

### 1.2 Repo structure (VERIFIED)

| Layer | File | Role |
|---|---|---|
| Lexer | `src/lexer.rs` (195 lines) | tokenizes, including units and literals |
| Parser | `src/parser.rs` (711) | builds the AST (`Robot`, `Func`, `Program`); `parse()` at `parser.rs:435`, `format_program()` at `:571` |
| Checker / Interpreter | `src/checker.rs` (1616) | checks types, units, provenance; the `Interp` runtime lives in the same file; trait `AiProvider` at `checker.rs:785` |
| HIR gate | `src/hir.rs` (1679) | the single effect checker that gates execution (`lower()` at `:1322`, `effect_violations()` at `:182`) |
| Transpiler (M5 slice 1) | `src/codegen.rs` (851) | translates `.hun → Rust` (std only) for `rustc` to compile; must match the interpreter byte-identically on the corpus |
| Core library | `src/lib.rs` (3020) | `Outcome`, `run_source()`, `run_source_with_provider()`, `Session` (`lib.rs:334`); unit tests live in this file |
| CLI | `src/main.rs` (350) | the `hun-interp` binary |
| C ABI | `src/ffi.rs` (376) + `include/hun.h` (49) | `hun_run_json`, `hun_free_string`, `hun_exit_code_for_outcome`, `hun_session_open/step/close` |

Main sources total 8,847 lines (8 files in `src/` plus the header). **VERIFIED** with `wc -l`.

`Cargo.toml`: `version = "0.6.2"`, `edition = "2021"`, `crate-type = ["rlib", "cdylib"]`, **no `[dependencies]`**. **VERIFIED**.

### 1.3 Execution path and host trust boundary (VERIFIED)

1. Synchronous path: `lexer → parser → HIR gate (lower + effect_violations) → interpreter`. A program that fails the HIR gate is not run (`README.md` Architecture, `src/lib.rs` `Session::open`).
2. AI path: `propose <joint> = ai("…")` only in `think` → `present(proposal_<joint>)` in reflex → `unwrap_untrusted` → `guard` → `set`. The unwrapped value stays bound to its source joint; crossing joints is a compile error (runtime reject as a backstop). **Consume-once** is not relaxed: one episode can command once per proposal, and reuse is rejected with a spent-episode reason and a hint (D42, `SPEC.md` §6).
3. No provider means the proposal is `Missing`, not `0.0` (D17). A Rust host plugs in its own responder through `AiProvider { fn propose(&mut self, joint, prompt) -> Option<f64> }` (`checker.rs:785-793`); returned values still enter only the proposal slot as `Untrusted`. **There is no key, HTTP or bundled model in the repo** (`SAFETY_CONTRACT.md` N7, `SPEC.md` §12).
4. Trust boundary: a host in the same process is trusted at the API level. This is not a sandbox: it can read motor state but cannot write motors directly through the public API (defined in `SPEC.md` §12 and `SAFETY_CONTRACT.md` N3).

### 1.4 Session API — what Android has to use (VERIFIED)

`Session` is the stateful mechanism that keeps safety state across control loops (D40):

- `Session::open(src, seeds, sensors)` (`lib.rs:346`): parses and runs the HIR gate **once**, then spawns a long-lived worker thread named `hun-session` with a `64 MiB` stack (`lib.rs:384-390`). If the HIR has a violation it returns `(None, Some(msg))` immediately and never opens a half-session.
- Seeds are mandatory: every joint with `ratelimits:` must have a seed from real state, finite and **inside the `[lo, hi]` of its limits**. No seed means the open is refused (it is never assumed to be 0), and an out-of-limits seed (for example `100rad` against ±3rad) is refused at open with a reason (D42).
- `Session::step(ai, sensors)` (`lib.rs:400`): runs one loop (think+reflex) with that loop's maps. All state (motors, rate anchor/path travel, hold, motor_origin, spent/consume sets, proposals, overrun counters) persists across steps. If the worker dies mid-run, it returns `trap` JSON `"session worker gone"` and does not crash the host.
- After a trap the session is **locked**: the next step returns the trapped snapshot without running or moving motors.
- `Session::motors()` reads the current motor values as a detached snapshot that cannot be written back; `close()` sends the shutdown command and joins the worker.

The matching C ABI in `include/hun.h` / `src/ffi.rs`: `hun_session_open` (returns `NULL` when seeds fail, same as Rust), `hun_session_step` (an unknown, closed or forged handle gives trap JSON, no crash; the handle is `(slot << 32) | generation` and is checked against a central registry before every deref, see `ffi.rs` SessionRegistry), `hun_session_close` (NULL-safe, idempotent).

By contrast, `hun_run_json` / `run_source` are **stateless per call** (cold start every time) and cannot serve as a rate boundary across calls (`SAFETY_CONTRACT.md` N8, `SPEC.md` §12).

### 1.5 Transpiler and CLI (VERIFIED)

- `--compile` accepts only programs that pass the same HIR gate as the interpreter. A program that is a compile_error in the interpreter must be the same compile_error in the compiler (same outcome and exit code).
- Differential corpus used by `tests/m5_diff.rs`: `examples/` (7 files) + `safety-tests/danger` (20) + `safety-tests/safe` (10) + `safety-tests-v2/danger` (20) + `safety-tests-v2/safe` (10) + the various `adversarial/` sets, **177 `.hun` files** in total. **VERIFIED** with `find … | wc -l` in this round. The figure 177 matches what `DECISIONS.md` D34/SAFETY S14 records, but the number of files *actually compared in this round* was not confirmed separately (see 1.8).
- Comparison uses `--json` schema v1, every field byte-strict, except `overruns` (a wall-clock counter), which is normalized on both sides. The serial cases `serial_deadline_*` pin `overruns` exactly where the result is deterministic (D43/D46). `motors_exact` and `reject_reasons` stay strict and are untouched by normalization.

### 1.6 Confirmed limitations (VERIFIED from `KNOWN_ISSUES.md` + `SAFETY_CONTRACT.md`)

- **Deadlines are wall-clock, not hard real-time** (N4): 10 consecutive overruns in reflex → trap+HOLD; think overruns are only counted, never trapped (D16).
- **The first move of a joint that has never been commanded is not ratelimited** (N1). Rely on the joint's own limits; do not rely on ratelimits alone.
- **Indexing `name[i]` is not available yet**: the lexer does not accept `[` `]` (fail-closed as a compile error, `KNOWN_ISSUES.md`).
- **A host in the same process is trusted** (N3): the contract is "no shortcut in the public API", not a sandbox.
- **No e-stop, watchdog or torque limit in the repo** (N4): real devices need their own, externally.
- **Multi-robot, calling C libraries from HUN, external providers**: not in the repo yet (N7).

### 1.7 Milestone status (VERIFIED from `ROADMAP.md`)

| Milestone | Status | Notes |
|---|---|---|
| M1 Language foundation | passed at interpreter level | parser/checker/interpreter have tests |
| M2 Safety + effect system | passed at interpreter level | invariants 1–8 have tests (K-01 closed) |
| M3 AI-native | passed | 4th test set: HUN 20/20 = Python 20/20 on new problems (D30) |
| M4 Learning/evolution | first cycle measured, 5/5 killed | |
| M5 Native compiler | slice 1 passed | transpiler `.hun → Rust`, not the full language yet |
| M6 AI brain | **criteria approved, no code yet** | `docs/M6_MEASUREMENT_CRITERIA.md` (D46); perception/memory/planning code not started |
| M7 Robotics simulation | demo exists | MuJoCo pick (`demo/mujoco_pick*.py`) |
| M8 Advanced robotics | not started | |
| M9 Self-evolving | not started | |

The 5-stage model-capable path (FFI for exported models → tensor → autodiff/JEPA → GPU kernels → world model through `ai()`) is a **draft of criteria awaiting the owner's approval** (`docs/MODEL_PATH_CRITERIA.md`, D47). There is no tensor, autodiff, GPU or world-model code in the repo. **VERIFIED**.

### 1.8 Gaps and caveats of this audit (important: read before drawing conclusions)

These are limits of this audit round itself, not defects found in the code:

1. **Gate/tests were not run in this round.** I did not confirm myself that `cargo test` or `scripts\gate.cmd` passes on HEAD `f663c62` (PARTIALLY VERIFIED for runtime status). Reason: this is a docs-only read-only audit under the forensic rules, and on this machine antivirus blocks launching exes freshly generated by the transpiler (see item 3). Any claim that "tests pass" therefore cites CI/`DECISIONS`/`SAFETY_CONTRACT` rather than a live run.
2. **Not all 8,847 lines were read.** Reading was targeted: `AGENTS.md`, `SAFETY_CONTRACT.md`, `KNOWN_ISSUES.md`, `ROADMAP.md`, the top of `SPEC.md` (§6, §12), `lib.rs` only for `Outcome`/`Session`, `ffi.rs` only for the ABI and registry, plus file structure and fingerprints from `grep`. Not every line of `checker.rs`/`hir.rs`/`codegen.rs` was traced in this round (the remaining safety-critical code is trusted through the test references in `SAFETY_CONTRACT.md`, which is a contract that "a test with this name exists"; not every test was opened).
3. **`struct SessionHandle` shows a dead-code warning** (`src/ffi.rs:185`): `rustc` warns that it is "never constructed" because the registry uses `(slot, generation, ptr as usize)` instead of this struct directly. It is an **unused leftover**, not a vulnerability (handle validation happens in the registry), but it should be cleaned up in an approved `ffi.rs` change (delete it or use it). Do not let the warning become normal, or it will hide real warnings later.
4. **No TODO/FIXME/unimplemented! in `src/`** (grep in this round found none). The main sources carry no labeled debt.
5. **`docs/` has only 2 criteria files + `index.html`**: `docs/M6_MEASUREMENT_CRITERIA.md` (89 lines) and `docs/MODEL_PATH_CRITERIA.md` (107 lines), both criteria-first documents, not implementation notes.

### 1.9 Android in the current repo: NOT IMPLEMENTED (VERIFIED)

A case-insensitive search of the whole repo for `android|jni|gradle|ndk|kotlin|AndroidManifest` found **no usable files among the visible files**. The only hits are in `.rustup/toolchains/` (rustc man pages) and `rustup-init.sh`, which are toolchain files, not project code.

Further confirmation from files checked directly:

- `Cargo.toml`: targets are the normal host; no `aarch64-linux-android` / `armv7-linux-androideabi`. `crate-type = ["rlib", "cdylib"]` works for Android in principle, but it has never been built as a `.so` for Android. **VERIFIED** (grep found no Android target in `Cargo.toml` or the workflows).
- `.github/workflows/` has `ci.yml`, `release.yml`, `pages.yml`. The release matrix is only `x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`, `x86_64-apple-darwin`; there is no Android job.
- No `AndroidManifest.xml`, no Gradle wrapper, no Kotlin/Java source, no NDK build script.

Conclusion: Android is **entirely new work**, not a switch to flip on something that already exists.

---

## Part 2 — Android Architecture RFC (draft proposal, not approved)

> This document is a **draft RFC**, not a decision. Starting Android code requires the owner to approve this RFC and the conditions in §2.8 to be met first. Do not claim from this document that Android is "supported".

### 2.1 Goals and non-goals

**Goals**

- Run the HUN `Session` on Android (a control/edge device running a simulation or a host stub) while keeping all 8 invariants of `AGENTS.md` and every contract S1–S15 in `SAFETY_CONTRACT.md`.
- Every motor command on Android must go through `guard()` in Rust only. UI/Kotlin/Java cannot call motors directly, not even in debug mode.

**Non-goals (excluded from this phase and this RFC)**

- No real hardware (simulation/stub only, per `AGENTS.md` "Never: Real robot hardware").
- No hard real-time promise; no replacement for e-stop/watchdog/torque limits (N4).
- No multi-robot; HUN programs do not call C libraries themselves (outside current scope, §12/N7).
- No relaxing of consume-once (D42), and no editing of frozen gate files or tests to make Android pass more easily.

### 2.2 Proposed architecture overview

```
┌─────────────────────────────────────────────────────────────┐
│ Android process (single — one session for its lifetime)    │
│                                                             │
│  UI / status display (Kotlin)                               │
│      │  shows motors_exact / reject_reasons / overruns       │
│      ▼  (read-only)                                         │
│  App Service (owns the Session)                             │
│      │  calls JNI: hun_session_open / step / close           │
│      ▼                                                       │
│  JNI bridge (as thin as possible — type conversion only,    │
│      │  no motor logic)                                      │
│      │  existing C ABI: hun_session_* (src/ffi.rs)           │
│      ▼                                                       │
│  Rust core: Session worker thread (stack 64 MiB)             │
│      HIR gate → Interp (guard / hold / origin / consume-once)│
│      │                                                       │
│      └─▶ stub motors / MuJoCo bridge (simulation only)       │
└─────────────────────────────────────────────────────────────┘
```

Principles that stay locked even if the RFC details change:

1. **One Session per program for the whole life of the service.** Never open a new session per step (that resets anchor/origin/spent and breaks S15/N8).
2. **The JNI bridge has no safety logic.** It converts `String/Map/ByteArray` ↔ `HashMap<String,f64>` + JSON schema v1 and nothing else. If JNI has to "decide" anything about motors, the design is wrong.
3. **AI and sensors enter only through the two existing slots.** ai is a proposal (`Untrusted`), sensor is a read-only value. There is no third slot that can write motors (invariant 1/3, S10).

### 2.3 Native layer: from the current cdylib to an Android `.so`

**Current state (VERIFIED):** `crate-type = ["rlib", "cdylib"]` plus the C ABI in `src/ffi.rs`/`include/hun.h`, usable from any language that speaks C. This is the asset that can be reused immediately at the API level.

**Work needed (proposal):**

| # | Work | Details | Risk to prove |
|---|---|---|---|
| N1 | Add Android targets | `aarch64-linux-android` as the main one (`arm64-v8a`), plus `x86_64-linux-android` for the emulator as an option | The current toolchain in `gate.cmd` is `stable-x86_64-pc-windows-gnu` for Windows. An Android build needs a separate NDK linker (`CC`). Do not change the toolchain of the existing gate (frozen file) |
| N2 | Check std compatibility | Rust std works with Bionic (Android libc), but `std::thread` with a 64 MiB stack has to be proven on real Android; ulimit/thread stack on Android is much lower than on desktop | **UNKNOWN until tried**, see §2.6 R-2 |
| N3 | JNI uses the existing C ABI first | First round: Kotlin `external fun` calls `hun_session_open/step/close` through `System.loadLibrary` directly, with no new Rust JNI code | Keep the new surface as small as possible (ponytail: do not write wrappers you don't need) |
| N4 | Panic safety unchanged | `ffi.rs` has a catch-panic → trap JSON contract; on Android it must be proven that a panic in the worker thread does not take down the whole process | Test with the same hostile input set as desktop |
| N5 | Handle registry unchanged | `(slot << 32) \| generation` validated before deref, guarding against stale/double-close/forged handles from Kotlin that died mid-run | Android lifecycle makes stale handles more likely than on desktop (see §2.4) |

> **Open decision:** expose `Session::motors()` as a separate JNI call, or read only from the `step` JSON? First-round proposal: read only from the step's `Outcome` JSON (the `motors`/`motors_exact` fields already exist in schema v1) so no new API is added. Add one only when there is a measurable use case where the JSON is not enough.

### 2.4 Service layer and Android lifecycle (the riskiest part of this RFC)

Android is not "a program that runs to the end". Activities and Services get killed, throttled (Doze/App Standby), limited in background execution and force-stopped. Proposed structure:

1. **A Foreground Service is the single owner of the Session.** `onCreate` opens the session (seeded from the initial simulated state); `onDestroy` closes the session properly and joins the worker. No Activity holds the handle directly.
2. **Service death = session death, never a session that silently disappears.** If the process is killed and restarted, a new session must be opened with seeds from the saved simulated state (the last guard-approved values that were persisted). Never seed with an invented 0 (violates D40.3/D42), and never claim rate state is "continuous" across process death. Record this as a known gap, like N8.
3. **Doze/thermal throttling is a new source of overruns.** HUN deadlines are wall-clock, so loops delayed by the OS will overrun and may trap after 10 in a row. This is not a bug; it is behavior to measure and report (`overruns`/`reject_reasons`). Do not fix it by automatically extending deadlines when overruns appear (that would be changing the criteria to make itself pass).
4. **Never use `hun_run_json` per step from an Android service.** Stateless every time = first move free every loop = ratcheting past the ceiling (violates S15). This document names it explicitly as an anti-pattern.
5. **Broadcast/permission.** If commands arrive remotely (for example over Wi-Fi) into the service, treat them as unauthenticated until proven otherwise. All incoming values still enter only the ai (proposal)/sensor slots as before, and an `AiProvider` on Android must be host code outside the repo (as in D25). No key/HTTP is embedded in the HUN project itself.

### 2.5 Connecting AI/sensors on Android

- `AiProvider` (`checker.rs:785`) is a Rust trait, so Android has two options:
  - **Option A (proposed for the first round):** the Kotlin host computes the answer and sends it as `ai_kv` (`"joint=value,…"`) into `hun_session_step`. This uses the existing C ABI, needs no Rust provider at all, and the values still enter the program as `Untrusted`.
  - **Option B:** write a Rust `AiProvider` in an Android-only wrapper crate that calls back into Kotlin through JNI (callback). More flexible, but it adds thread/panic/JNI-callback surface that has to be proven again. Excluded from the first round until option A is shown to be insufficient for a measurable reason.
- Sensors: read from the simulation's Android sensors/HAL and send as `sensor_kv` per step. Since D85 a malformed or unparseable sensor entry makes the step an `input_error` reply that runs no round (before, it was dropped as "no value"; never a fake 0.0), and a NaN or infinite reading in any spelling is Missing (D76). This fail-closed behavior is what we want on Android too.
- On-device ML models (for example TFLite/NNAPI), if used, **must live outside the HUN repo** and deliver results only through the ai slot. This matches the model-path constraint (`docs/MODEL_PATH_CRITERIA.md` §7: no key/HTTP/bundled model in the repo). Do not embed a bundled model or call a cloud API from inside the HUN library.

### 2.6 Android-specific technical risks (UNKNOWN until proven)

| ID | Risk | How to prove/mitigate |
|---|---|---|
| R-1 | **64 MiB stack per session worker** (`lib.rs:386`). Android's default thread stack is much lower and more constrained than desktop; spawning a 64 MiB thread may fail or be killed under memory pressure | Try spawning on real devices/emulators for every ABI. If it fails, redesign (reduce frame size iteratively per D14) rather than silently lowering the documented ceiling. This needs its own decision in DECISIONS |
| R-2 | **Wall-clock deadlines under Doze/CPU throttling**: reflex loops may overrun often enough to trap so frequently that it becomes unusable | Measure `overruns`/`trap` rate on real devices under Doze. Pass criteria must be set before measuring (no adjusting after seeing results, same as M6 criteria §5) |
| R-3 | **Process death cuts the session**: rate anchor/origin/spent are lost with the process | Accept as a clearly recorded gap (like N8) and persist seed values in service storage. Never claim "state is continuous across restart" |
| R-4 | **Cross-language JNI/C ABI**: Kotlin garbage, string lifetimes or bad threading timing cause stale handles to be reused | Use the existing validating registry; do not cache pointers across steps in Kotlin; test stale/double-close the same way as the D40 red-team |
| R-5 | **No NDK or test device on the current machine**: nothing can be proven on real Android yet | An emulator or real device plus an NDK with a recorded version is needed before coding starts (see §2.8) |
| R-6 | **Antivirus/policy on the dev machine** blocks freshly generated exes, so the differential test on Windows cannot run fully (see item 3) | A dev-machine problem rather than an Android one, but it limits confirming that the transpiler still matches the interpreter before porting. The policy on the owner's side must be cleared before the gate on Windows counts as "passing" |

### 2.7 Proposed test plan (not started; awaiting owner approval)

Ordered from cheap and fast to expensive. Please do not skip steps:

1. **The existing host unit/differential tests must be green on desktop first** (`scripts\gate.cmd` + CI). Do not start an Android port on a base where the gate is already red.
2. **Build-only spike:** compile `hun_interp` as a `.so` for `aarch64-linux-android` without touching motor logic (measure: the file is produced, `nm -D` shows `hun_session_*`, it loads in the emulator). Pass/fail criteria are recorded before running.
3. **JNI smoke:** open a session from Kotlin, step with the same ai/sensor set as `examples/pick.hun`, and compare the JSON with the desktop interpreter exactly (except `overruns`, per the existing rule).
4. **Lifecycle tests:** killing the service mid-session → restart must clearly refuse or reseed, never resume silently; cancelling the Activity does not affect the session; double-close does not crash.
5. **The existing hostile tests:** run `adversarial/` plus all 60 safety-suite files through the Android build; they must give the same outcome/exit codes as desktop (compile_error=2, reject=3, trap=4, ok=0).
6. **Measurement with harness v3:** any claim about Android (timing, overrun rate, correctness) must be measured on an unseen set with frozen sha256 per `docs/M6_MEASUREMENT_CRITERIA.md` §0. No claims from the training set.

### 2.8 Conditions before starting Android code (this RFC's gate)

Do not start 2.3–2.7 until every item is done:

- [ ] The owner approves this RFC (recorded in `DECISIONS.md` with the sha256 of the approved document, like D46/D47)
- [ ] An NDK plus a device/emulator with recorded versions, and the build spike (2.7 step 2) is a **proposal awaiting approval**, not started early
- [ ] A decision on the 64 MiB stack on Android (R-1): how it will be proven and what counts as failing
- [ ] Confirmation of simulation-only scope, with no real hardware in the first phase
- [ ] `scripts\gate.cmd` on desktop is green on the commit the Android branch will fork from (resolve the AV issue on the owner's machine first, see item 3)

### 2.9 Options ruled out, and why

| Option | Ruled out because |
|---|---|
| Call `hun_run_json` per step (stateless) | Violates S15/N8: rate/origin/spent reset every loop, so it can be ratcheted (see §2.4 item 4) |
| Re-implement `guard` logic in Kotlin "for speed" | Creates two copies of the safety gate that will drift apart. Invariant 1 says there is one path to the motors (S10); a duplicate is a bug waiting to happen |
| Use the transpiler `--compile` output directly as a native Android binary | A transpiled binary is a host-CPU executable, not a `.so` an Android process can load, and there is no host runtime for Android yet. Use `Session`/C ABI as the core first |
| Embed a bundled AI model or cloud API in the library | Conflicts with N7 and model-path criteria §7 (no key/HTTP/model in the repo) |
| Lower the stack/documented limits to make Android easier | That is changing the criteria to make itself pass. It needs a separate decision in DECISIONS and fresh proof (D14 already records the iterative approach) |

---

## Part 3 — Limits of the audit machine in this round (VERIFIED from an earlier live run)

On this Windows machine, `cargo test` fails only on `compiled_matches_interpreter_on_corpus` (`tests/m5_diff.rs`) with Win32 error 225 when launching exes freshly generated by the transpiler in `%LOCALAPPDATA%\Temp\hun-m5-diff` (the `.exe` files are still on disk, ~4.9–5.1 MB each, several dozen of them). The cause is the machine's antivirus blocking launches of newly created executables.

Per the owner's instruction: **never disable, change or add exclusions in McAfee/Defender**, and never edit frozen tests (`tests/` is on the freeze list in `scripts/preflight.cmd`) to get around this error.

Effect on Phase 0: this document cites "tests pass" only from `SAFETY_CONTRACT.md`/CI/DECISIONS, not from a live run in this round, and Phase 0 is **not closed** until the owner resolves the AV issue and runs `scripts\gate.cmd` to confirm on the HEAD this document cites.

---

## Scope confirmations

- **No source code changed.** This adds only this docs file (and, once the owner approves, a record in `DECISIONS.md`).
- **No changes to `scripts/gate.cmd`, `tests/`, `safety-tests{,-v2}/` or any expected files.** All are frozen (`scripts/preflight.cmd` D43).
- **Antivirus (McAfee/Defender) not touched** in any way.
- **No real hardware, no real provider/key/HTTP.** Simulation/stub only.
- **No Android code started.** This RFC is a proposal awaiting owner approval per §2.8.

---

*Phase 0 audit on `hermes/long-term@f663c62`. Status: awaiting owner review and approval. Part 1 (audit) can be used as evidence now. Part 2 (Android RFC) has no effect until its approval is recorded in `DECISIONS.md`.*
