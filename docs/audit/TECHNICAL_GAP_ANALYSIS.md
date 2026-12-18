# Technical gap analysis (v0.9.0)

What HUN v0.9.0 can do today, what a team evaluating it as an AI-to-robot safety runtime would need, and the gap between the two. Labels follow [AUDIT_V0.9.0.md](AUDIT_V0.9.0.md). Effort figures are this audit's estimates and are marked Unverified; nobody has timed this work.

## 1. What exists (Verified on `404dd31`)

| Capability | State | Evidence |
|---|---|---|
| Language and checker | Units as types, `guard()` as the only motor path, AI values marked as untrusted at compile time, `hold: keep/zero`, rate limits per round, deadlines measured on the wall clock | `SPEC.md`, `SAFETY_CONTRACT.md` S1 to S15 |
| Runtimes | Interpreter and a Rust transpiler that agree on the frozen suites and on 150 random programs | `scripts/gate.sh`, `scripts/diff_fuzz.py` |
| Stateful control | `Session` keeps motors, anchors and travel across steps; refuses unseeded capped joints; locks after a trap | S15, `tests/` |
| Typed Rust API | `SafetyCore::load`, `SafetyController::step(StepInput) -> StepReport` with per-round reject reasons and hold evidence | `src/safety.rs`, 12 tests |
| C ABI | Opaque handles (D64), session functions, header `include/hun.h`, Python `ctypes` example | `examples/c_abi_consumer.py` |
| ROS 2 path | `hun-ros2-bridge` (Rust, line protocol on stdin/stdout), Python client, `hun_safety_node`, fake AI node, offline demo | `integrations/ros2/`, 7 bridge tests, demo `--check`, stub rclpy test |
| Evidence tooling | 140 tests, 60 safety suites, fuzz smoke, property smoke, differential fuzz, 24 fault-injection tests, timing benchmark | `bash scripts/gate.sh` and the scripts above |

## 2. Measured performance (Verified, this VM only)

Shared Linux VM, 4 CPUs at 2.30 GHz, load average about 6 at the end. Numbers on a dedicated machine are UNKNOWN.

| Path | p50 | p99 | max | Command |
|---|---|---|---|---|
| One round, in process (`pick`, `mujoco_pick3`, `arm3_sensor`) | 1.0, 3.3, 5.7 µs | not separately reported | | `python3 scripts/bench.py` |
| `Session::step` (same three) | 33, 44, 46 µs | 64, 82, 82 µs | 5.4, 30.2, 1.5 ms | same |
| C ABI session step | 38, 48, 45 µs | | | same |
| ROS 2 bridge step, round trip over pipes (`arm3.hun`) | 99 to 105 µs | 170 to 191 µs | 2.6 to 3.6 ms | `docs/audit/probes/bridge_probe.py` [1], two runs |
| Bridge memory, 3 proposals per step | grows about 0.26 KB per step; 108 MB RSS after 400,000 steps | | | `docs/audit/probes/bridge_mem.py` |

The session step costs about 30 to 40 µs more than the round itself because each step crosses to a worker thread (KNOWN_ISSUES). At 50 Hz (20 ms per tick) none of this is a bottleneck. The tail is what matters: a 30 ms maximum is longer than one 50 Hz tick.

## 3. Gaps

Each gap lists what is missing, why it matters for the proposed positioning, and a proposed fix. "Owner" means the step needs the owner's decision under AGENTS.md or the project instructions.

### T-1. Documentation and release integrity

Missing: README, website, ROADMAP, SAFETY_CONTRACT, KNOWN_ISSUES, DECISIONS index, HAZARD_BENCHMARK_CRITERIA header and the BENCHMARKS label are out of date (AUDIT F6). Nothing in the gate checks them, and releases have outrun them (F8).

Fix (Recommendation): one docs-sync PR, then a `scripts/check_docs.py` step in the gate that fails when `Cargo.toml`'s version, the newest CHANGELOG heading, README's evidence line and the website disagree, and when README's test count differs from what `cargo test` reports. Small, no behaviour change. Estimate: under a day (Unverified).

### T-2. No time in the safety model (H-1)

Missing: `ratelimits:` is per round. HUN never sees the time between rounds, so the host's loop rate sets the real speed limit.

Fix (Recommendation): add an optional monotonic timestamp to `StepInput` and the bridge protocol. When a program declares a time-based cap (syntax to be decided), HUN caps travel by elapsed time and refuses a step that arrives sooner than a declared minimum period. Programs without it behave as now. Owner: yes (new syntax and a new D-entry). Estimate: several days including frozen tests (Unverified).

### T-3. Unbounded consumed-proposal record (H-2)

Missing: the record that enforces consume-once (S6) is never pruned.

Fix (Recommendation): monotonic proposal ids per joint, keeping only the highest consumed id. The current API takes proposals without ids, so the bridge would assign them. Must keep every S6 test green and add a long-run memory test (RSS flat over 1,000,000 steps). Owner: yes (D-entry; the change is internal but touches a safety property). Estimate: a few days (Unverified).

### T-4. Fault injection stops at `Session`

Missing: `tests/fault_injection.rs` covers `Session` but not `SafetyController` or the bridge (`docs/FAULT_INJECTION.md:92`). Nothing injects a malformed protocol line, a partial line, a stalled pipe, a NaN in JSON, a duplicate proposal or a bridge crash.

Fix (Recommendation): a bridge fault suite in `integrations/ros2/hun_bridge/tests/` plus API-level cases that mirror the existing 24. No behaviour change unless a test finds a bug. Estimate: two to three days (Unverified).

### T-5. Safety-relevant logic lives in untested Python (H-4, H-5, H-6)

Missing: the node decides freshness from receive time, re-sends one AI message for up to 25 ticks, and blocks on a read with no timeout. The stub test checks message counts, not these paths.

Fix (Recommendation): move freshness and proposal identity into the bridge, where Rust tests can cover them. The bridge takes the message stamp and an id; the Python side becomes transport. Add a read deadline and a restart path to the client, with tests that kill or stall the bridge. Owner: the protocol change needs a D-entry. Estimate: several days (Unverified).

### T-6. ROS 2 has never run for real

Missing: CI runs the nodes against a stub `rclpy`. No job installs ROS 2.

Fix (Recommendation): a CI job in a `ros:humble` (and later `jazzy`) container that builds the bridge, starts the node, the fake AI and a `ros2_control` mock arm, and checks the same summary line as `run_demo.py --check`. Public-repo Actions minutes are free, so this spends nothing. Estimate: two to four days, mostly container setup (Unverified).

### T-7. No real model has gone through `AiProvider`

Missing: issue #57. The seam exists (D25) but has only seen scripted values.

Fix (Recommendation): an example provider for a local model (no key, no spending) and one for a hosted API, the second run only by the owner with the owner's key. Record what fraction of real model outputs HUN rejects and why. Owner: yes for any hosted model (spending, key). Estimate: two days for the local path (Unverified).

### T-8. Evidence mostly checks HUN against itself (AUDIT F10)

Missing: an oracle written independently of HUN. Frozen suites, the transpiler comparison, the demo's fake AI and the stub `rclpy` were all written by the same project.

Fix (Recommendation): finish D59 (draft PR #70 has the guard library and oracle), add property tests whose expected result comes from a separate, small reference model of the guard rules, and run issue #54's adversarial cases. See [COMPETITIVE_BENCHMARK_PLAN.md](COMPETITIVE_BENCHMARK_PLAN.md).

### T-9. Verdict meaning (H-3)

Missing: a way for the host to tell "AI target applied" from "held for a missing sensor" without parsing strings.

Fix (Recommendation): per-joint outcome in `StepReport` (applied, held, rejected) and the matching field in the bridge reply. Additive for Rust callers that ignore new fields; a breaking change for code that matches `Verdict` exhaustively if a variant is added. Owner: yes (D-entry; may set the next version number).

### T-10. Distribution

Missing: no crates.io release, MSRV 1.100.1 without a recorded reason although 1.97 builds, the bridge is not a release asset, and there is no Python package.

Fix (Recommendation): record or lower the MSRV with a CI job that proves it; add the bridge binary to release assets; publish to crates.io only with the owner's yes (it is a public, permanent act). A Python wheel can wait until someone asks for one.

### T-11. Benchmarks do not cover the API or the bridge

Missing: `docs/BENCHMARKS.md` says so. This audit measured the bridge but did not add it to `scripts/bench.py`.

Fix (Recommendation): add the two probes' measurements to `bench.py` with the same reporting, and rerun the table at the next release. Report tails, not only medians.

### T-12. No audit log

Missing: issue #58. Reject reasons and hold evidence are returned per step and then lost unless the host logs them.

Fix (Recommendation): an append-only JSON-lines log in the bridge with program hash, inputs, verdict and outcome per step, behind a flag. Useful for any later pilot. No safety-path change.

### T-13. Release binaries are not reproducible

Verified: the published Linux binary passes the suites but is not byte-identical to a local build. Low priority. Recommendation: document the build command and toolchain in RELEASING.md; full reproducibility can wait.

## 4. What the external review got wrong here

- It treats "Python support" as present. Python reaches HUN through `ctypes` or the bridge protocol only (AUDIT section 3).
- It lists HIL testing for P2. AGENTS.md forbids real hardware. T-6 and T-7 cover what can be done in simulation.
- It does not mention T-2, T-3, T-5 or H-12, which this audit rates as the most important technical gaps.
