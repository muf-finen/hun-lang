# Audit of HUN v0.9.0

Phase 1 of the owner's independent-audit request (2026-12-18). This audit changed no code, test or existing document. It reads the v0.9.0 release, runs the existing checks, and adds a few read-only probes of the ROS 2 bridge. Recommendations here are proposals; nothing starts until the owner approves priorities (Phase 2).

Each statement carries one of three labels:

- **Verified**: checked on commit `404dd31` with the command or file:line given.
- **Recommendation**: what this audit proposes. Not a fact about the code.
- **Unverified**: an assumption or projection. Treat it as UNKNOWN until measured.

Companion documents: [TECHNICAL_GAP_ANALYSIS.md](TECHNICAL_GAP_ANALYSIS.md), [SAFETY_GAP_REGISTER.md](SAFETY_GAP_REGISTER.md), [COMPETITIVE_BENCHMARK_PLAN.md](COMPETITIVE_BENCHMARK_PLAN.md), [PRODUCT_STRATEGY.md](PRODUCT_STRATEGY.md), [ROADMAP_V0.10.0.md](ROADMAP_V0.10.0.md).

## 1. What was audited and how

| Item | Value |
|---|---|
| Release | `v0.9.0`, tag on `404dd31`. `main` was at the same commit during the audit, so tag and main are identical (`git rev-parse v0.9.0^{commit}`) |
| Machine | Linux 6.18 x86_64 VM, Xeon 2.30 GHz, 4 logical CPUs, 16 GB, rustc 1.100.1, Python 3.13. Shared and loaded (load average about 6 at the end of the benchmark) |
| Scope | README, CHANGELOG, ROADMAP, SAFETY_CONTRACT, SPEC (header), DECISIONS (index, D59, D61 to D65), KNOWN_ISSUES, docs/BENCHMARKS, docs/FAULT_INJECTION, docs/RELEASING, docs/HAZARD_BENCHMARK_CRITERIA, `src/safety.rs`, `integrations/ros2/`, `.github/workflows/`, release assets, open issues and PRs |
| Not done | Real ROS 2 (not installed here), real hardware (AGENTS.md forbids it), a line-by-line review of `src/lib.rs`, `hir.rs` and `codegen.rs`, any outside reviewer |

## 2. Checks that pass (Verified)

| Check | Result | Command |
|---|---|---|
| Project gate | PASS. 140 tests: 84 library, 1 binary, 1 author guide, 8 CLI, 24 fault injection, 9 M5 differential, 12 safety API, 1 doctest. Safety suites 60/60 | `bash scripts/gate.sh` |
| Lock file | PASS | `python3 scripts/gate_extra.py` |
| Fuzz smoke | 300 cases, all outcomes controlled | `python3 scripts/fuzz-smoke.py --cases 300 --grammar 120` |
| Property smoke | 200 cases, 0 failures | `python3 scripts/property_smoke.py` |
| Differential fuzz | 150 cases, interpreter equals compiled binary, D53 property holds | `python3 scripts/diff_fuzz.py --cases 150` |
| ROS 2 bridge crate | 7 tests pass | `cargo test --manifest-path integrations/ros2/hun_bridge/Cargo.toml` |
| ROS 2 offline demo | CHECK PASS: 230 ticks, 34 rejected, 11 with a missing sensor, 0 out-of-range commands reached the simulated arm | `python3 integrations/ros2/python/run_demo.py --check` |
| Nodes against stub rclpy | PASS | `python3 integrations/ros2/tests/test_nodes_with_stub_rclpy.py` |
| CI on `404dd31` | Every job succeeded, including `gate-linux`, `ros2-bridge-demo`, the M5 differential on Linux and macOS, and the release build | `gh api repos/muf-finen/hun-lang/commits/404dd31.../check-runs` |
| Published Linux asset | `sha256sum -c` OK, `--version` prints `hun-interp 0.9.0`, and the downloaded binary passes `scripts/gate_suites.py` 60/60. It is not byte-identical to a local build (the build is not reproducible; no claim was made that it is) | release asset download via the REST API |

## 3. The external review: where it is right and where it is wrong

The owner pasted an external review of v0.9.0. It is mostly accurate. Checked claim by claim:

| Review claim | Verdict | Evidence |
|---|---|---|
| v0.9.0 adds a typed Rust API (`SafetyCore::load`, `SafetyController::step`, `Verdict::{Accepted, Rejected, Held}`) | Right | `src/safety.rs` |
| ROS 2 demo: 230 ticks, 34 rejected, 0 out-of-range commands, fake AI, simulated arm, real ROS 2 not run in CI, nodes tested against a stub | Right. One addition: the 50 Hz rate is simulated time, not a wall-clock loop | `integrations/ros2/README.md`, reproduced above |
| 24 fault-injection tests; frozen and small flipped sensor values are recorded as gaps | Right | `tests/fault_injection.rs`, `docs/FAULT_INJECTION.md` |
| Benchmark numbers (0.98 µs round, 27.4 µs session step, 23,839 µs max) | Right as quoted. The label says 0.8.0; see the next row | `docs/BENCHMARKS.md` |
| "The benchmark is of v0.8.0, not v0.9.0" | Half right. The label says 0.8.0 because the version bump came after the run, but the run already included the D63 to D65 session changes. A rerun on `404dd31` gives the same order of numbers: session step p50 33, 44 and 46 µs (doc: 27, 42, 44), max 30 ms (doc: 24 ms) on a loaded VM | `python3 scripts/bench.py` on `404dd31` |
| README evidence is v0.8.0 | Right. README says "103 tests pass at e946c61 (v0.8.0)" (`README.md:169`); the real count is now 140. README does not mention the Safety API or the ROS 2 node at all | `grep -n "ros\|SafetyCore" README.md` finds nothing |
| CHANGELOG says the latest release is v0.8.0 | **Wrong.** CHANGELOG has a full `[0.9.0]` section. The sentence the reviewer probably saw is in `ROADMAP.md:8`: "the latest release in CHANGELOG.md is 0.8.0" | `CHANGELOG.md:8` |
| ROADMAP status is v0.6.2 | Right | `ROADMAP.md:3,6` |
| SAFETY_CONTRACT heading says v0.5.0+ | Right. It also lacks rows for the D61 API facade and its "How to verify" commands only work on Windows (`.venv\Scripts\python.exe`) | `SAFETY_CONTRACT.md:1,50-56` |
| "No benchmark against a hand-written guard" | Right about results, but the review missed that this comparison is already designed: D59 (owner-approved) pre-registers HUN against Python plus a guard library, and draft PR #70 holds the guard library and oracle. It has no Rust arm | `DECISIONS.md` D59, PR #70 |
| No live AI integration | Right. The `AiProvider` seam exists (D25); no model has been run through it. Issue #57 is open | `src/lib.rs`, issue #57 |
| HOLD is not right for every situation | Right, and HUN already says so: SAFETY_CONTRACT N4 makes e-stop, torque limits and watchdog external | `SAFETY_CONTRACT.md` N4 |
| 0 stars, 0 forks | Right at audit time | `gh api repos/muf-finen/hun-lang` |
| HUN "supports Rust, Python and ROS 2" (proposed positioning) | Partly. Rust: yes, from git only (not on crates.io). Python: only through the C ABI with `ctypes` (`examples/c_abi_consumer.py`) or the bridge's line protocol; there is no Python package. ROS 2: offline and stub only | `cargo search hun-interp` finds nothing; release assets contain only `hun-interp` binaries |
| P2: hardware-in-the-loop in a controlled environment | Conflicts with a current project rule. AGENTS.md says "Never: real robot hardware (simulation only)" (`AGENTS.md:53`), and the project instructions require the owner's approval for any hardware operation. Only the owner can change that | `AGENTS.md:52-53` |

## 4. Findings the review did not report

Severity is this audit's judgement: **High** means it would mislead or fail an outside evaluator who runs HUN as documented; **Medium** means a real gap with a workaround; **Low** means credibility or hygiene.

### F1. The rate cap is per step, not per second (High, Verified)

`ratelimits:` caps travel per control round (`SPEC.md:125`). HUN has no notion of the time between rounds, so the velocity it allows is the cap times however often the host calls `step`. With `arm3.hun` (cap 0.2 rad), ten back-to-back steps moved `j1` from 0 to 2.0 rad in 1.0 to 1.1 ms of wall time, about 1,800 to 2,000 rad/s, and every step was `accepted`.

```
python3 -I docs/audit/probes/bridge_probe.py \
    integrations/ros2/hun_bridge/target/release/hun-ros2-bridge integrations/ros2/arm3.hun
[2] j1 moved 0 -> 2.00 rad in 10 accepted steps over 1.01 ms wall time (= 1983 rad/s); the cap is 0.2 rad per step
```

This is documented behaviour, not a bug in the code. It matters because the proposed positioning is a runtime enforcement layer: a buggy or hostile host loop (a timer misconfigured to 1 kHz, a retry loop) multiplies the allowed speed without any reject. The ROS 2 README tells the user to "pick the cap for one tick at `rate_hz`", which puts the safety of the limit in a host parameter HUN never sees.

### F2. Memory grows without bound in a long-running safety node (High, Verified; daily figure Unverified)

KNOWN_ISSUES already says consumed proposals are never pruned. This audit measured what that means for the ROS 2 bridge, which receives a fresh proposal per joint per tick:

```
python3 -I docs/audit/probes/bridge_mem.py <bridge> integrations/ros2/arm3.hun 400000
step 0:      VmRSS 3044 kB
step 100000: VmRSS 29320 kB
step 200000: VmRSS 55592 kB
step 400000: VmRSS 108196 kB   (VmHWM 132756 kB)
```

That is about 0.26 KB per step. **Unverified projection:** at the demo's 50 Hz, growth would be about 47 MB per hour and about 1.1 GB per day, if it stays linear. A design partner who leaves the demo node running overnight would see this.

### F3. `Verdict::Accepted` does not mean the AI target was applied (Medium, Verified)

When a sensor the program reads is missing, HUN applies HOLD and the AI target is not used, but the verdict is `accepted` (`integrations/ros2/README.md:66`, probe [3]: `verdict=accepted j1_sent=0.0 missing=['q2'] hold=['HOLD(keep) (missing sensor)']`). `Verdict::Held` means something else: the program trapped and the controller is locked (`src/safety.rs:260-267`). A host that branches on the verdict alone will log a held round as a success. The doc comment on `StepReport::hold_evidence` says "recorded on trap" (`src/safety.rs:289`), but the field also carries missing-sensor holds.

### F4. Freshness and failure handling live in untested Python host code (Medium, Verified)

The ROS 2 node, not HUN, decides what counts as fresh:

- Sensor and proposal timestamps are the node's receive time (`hun_safety_node.py:69,72`), not the message's `header.stamp`. A message that was delayed in transit counts as fresh.
- A proposal stays usable for `proposal_timeout = 0.5 s` (`hun_bridge_client.py:117,164`), so the node re-sends the same AI target as a new proposal on up to 25 ticks at 50 Hz. HUN's consume-once rule (S6) is per proposal, so it cannot see this.
- `BridgeClient._read` blocks on `readline()` with no timeout (`hun_bridge_client.py:76`). A hung bridge stalls the node's timer callback, and the node stops publishing. The controller then keeps its last command, with no heartbeat telling it why.

None of this is covered by `tests/fault_injection.rs`, which says so (`docs/FAULT_INJECTION.md:92`).

### F5. The demo safety program checks that sensors exist, not that they agree (Medium, Verified)

`integrations/ros2/arm3.hun` only wraps the AI path in `present(sense qN)`. Probe [4]: with `q1` reading 1.9 rad while `j1` was last commanded 0.0, a proposal of 0.2 was accepted. HUN can express a tracking check in the program; no example does. Frozen and small wrong sensor values are already registered gaps (N5).

### F6. Documentation drift beyond what the review listed (Low, Verified)

In addition to README, ROADMAP, SAFETY_CONTRACT and BENCHMARKS:

| File | Problem |
|---|---|
| `docs/index.html:218,314,375` | Website says v0.8.0 and 103 tests; no Safety API or ROS 2 |
| `KNOWN_ISSUES.md:3` | Dated v0.6.2 although it contains D63 to D65 items |
| `DECISIONS.md:3` | Index is "as of 2026-12-13" and stops at D25; entries run to D65 |
| `docs/HAZARD_BENCHMARK_CRITERIA.md:3` | Says "draft, awaiting owner approval"; D59 records the approval |
| `src/safety.rs:289` | `hold_evidence` doc comment (F3) |
| `docs/FAULT_INJECTION.md`, `docs/BENCHMARKS.md` | "Not covered / not measured: the ROS 2 bridge and the typed API." Still true; this audit adds bridge numbers but did not change those files |

### F7. Issue, PR and tag hygiene (Low, Verified)

- Issue #53 asks for a comparison against hand-written Python and Rust guards ("correctness, latency, memory, lines of code, and bugs caught"). v0.9.0 shipped timing benchmarks and the CHANGELOG labels them "(issue #53)". The comparison part is not done.
- Issues #55 (fault injection) and #56 (ROS 2 bridge) were delivered in #74 and #73 but are still open.
- PRs #47 (README, superseded by the v0.9.0 README rewrite) and #43 (D52) are open and waiting on the owner.
- Remote tag `0.9.0` (no `v`) points at the same commit as `v0.9.0`. RELEASING.md forbids an agent deleting tags; it is the owner's call.

### F8. Release cadence (Low, Verified)

There are 23 releases between 2026-12-12 and 2026-12-18 (`gh api repos/muf-finen/hun-lang/releases`), four of them MINOR bumps in three days. RELEASING.md says "Batch merged work into one release. Do not tag every merge." The v0.9.0 docs drift (F6) is what happens when releases move faster than the docs.

### F9. Adoption friction (Low, Verified)

- `Cargo.toml` declares `rust-version = "1.100.1"`, but the crate builds on rustc 1.97.0 (`cargo +stable build --release --ignore-rust-version`). A recent MSRV with no recorded reason blocks users on distribution toolchains.
- The crate is not on crates.io, and the bridge binary is not a release asset, so every ROS 2 user builds from git.
- The ROS 2 path needs Rust, Python and ROS 2 together.

### F10. Evidence that only checks the project against itself (Medium, Verified)

Most evidence compares HUN with HUN: frozen suites written by the project, the interpreter against its own transpiler, the offline demo against its own scripted fake AI, nodes against a stub rclpy. These tests are useful and they pass, but none uses an oracle written independently of HUN. The D59 oracle (PR #70, draft) is the first one and is not finished.

### F11. Scope in the public docs (Low, Verified)

`docs/` holds six documents about an "Android cognitive architecture" (`HUN_ANDROID_COGNITIVE_ARCHITECTURE.md`, `ANDROID_ROADMAP.md`, `COGNITIVE_DATA_CONTRACT.md`, `INTERFACES.md`, `PHASE0_AUDIT_ANDROID_RFC.md`, `M6_SLICE_PLAN.md`). Each is labelled as a proposal, but an evaluator looking for a safety runtime will find them next to the safety docs.

## 5. Answers to the eight audit questions

| Question | Answer (details in the companion docs) |
|---|---|
| 1. Documentation inconsistencies | F6 plus the review's list, except its CHANGELOG claim |
| 2. Missing or outdated safety claims | SAFETY_CONTRACT version and D61 rows; F1 (rate per step) is not stated as a non-guarantee; F3 verdict meaning |
| 3. Implemented but not properly tested | Bridge and typed API under faults (F4); real ROS 2; `AiProvider` with a real model |
| 4. Tests that check only internal assumptions | F10 |
| 5. Integration gaps | F4, F9, no real ROS 2, no real model |
| 6. Performance bottlenecks | Session thread hop (25 to 46 µs p50); bridge round trip p50 about 100 µs, max 2.6 to 3.6 ms; tail latency in ms on a shared VM; F2 memory |
| 7. Architectural weaknesses | F1 (no time in the safety model), F2 (unbounded consume-once record), F4 (safety-relevant logic split across Rust and untested Python) |
| 8. Security and fault-handling weaknesses | F4 (blocking read, receive-time stamps), any ROS node can publish to the controller topic directly (SAFETY_GAP_REGISTER H-12), host trusted in-process (N3), `ai:` sensor prefix |

## 6. Bottom line

The core does what SAFETY_CONTRACT says, and every documented check passes on the released commit. The review's main criticisms hold, except that CHANGELOG is up to date and that a fair comparison benchmark is already designed (D59).

Three issues the review did not see matter more than the document drift: the rate cap is per step (F1), the bridge leaks memory at a rate that shows within a day (F2), and safety-relevant freshness logic sits in untested Python (F4). They should be settled before any outside team runs the ROS 2 node. Fixing F1 and F3 changes behaviour a host can observe, so each needs a DECISIONS entry and the owner's approval.
