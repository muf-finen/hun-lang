# HUN architecture audit for formal verification

Phase 1 of the formal verification research. Every statement below was
checked against the code at the commit named, by reading the file or by
running something. Where a statement comes only from a document, it says
so.

- Repository: `muf-finen/hun-lang`
- Audited commit: `d34edef` (main, after PR #83). The first pass was made at
  `effe43d`; everything that mattered was re-checked at `d34edef`.
- Latest release tag: `v0.9.0`. Main is 33 commits ahead of it
  (`git log --oneline v0.9.0..origin/main | wc -l`). Main adds D67
  (`min_period`), D68 (bounded spent-episode record) and D69 (per-joint
  outcomes in `StepReport`), none of which is in a release yet.
- Crate: `hun-interp` 0.9.0, `rust-version = "1.100.1"`, std only, no
  dependencies.

## 1. What the code actually is

`src/` has 10,511 lines of Rust in nine files:

| File | Lines | What it does (read in the code) |
|---|---|---|
| `lexer.rs` | 195 | Tokens. Rejects `[`, so index syntax is a compile error (contract N6) |
| `parser.rs` | 733 | AST, with parse-depth and chain-length limits (S11) |
| `hir.rs` | 1,949 | Second front end used by the transpiler gate: types, units, effects, presence narrowing, implicit-flow check for AI values (D53) |
| `checker.rs` | 1,739 | Type/unit/effect checker and the tree-walking interpreter `Interp`. Holds the runtime `guard` (line 1350), `Stmt::SetMotor` (line 1130), `anchor_rates` (line 1025), `rate_eps` (line 47) and `apply_hold_zero` (line 56) |
| `lib.rs` | 3,747 | `run_source` (stateless), `Session` (line 396, state kept across steps), `on_big_stack` (each run on a 64 MiB worker thread), most unit tests |
| `safety.rs` | 489 | Typed Rust API (D61): `SafetyCore`, `SafetyController::step`, `StepReport` |
| `ffi.rs` | 436 | C ABI (`hun_run_json`, `hun_session_*`) |
| `codegen.rs` | 873 | M5 transpiler HUN → Rust. The generated program carries **its own copy** of guard, rate anchoring and hold (`Ctx::guard` at line 145, its own epsilon at line 163, its own `apply_hold_zero` at line 46) |
| `main.rs` | 350 | CLI |

So there is no separate "safety engine". The safety rules live inside the
interpreter's `guard` builtin and `SetMotor` statement, and a second copy
lives in the transpiler's runtime template. The two are kept in step by a
differential test over a corpus of programs (`tests/m5_diff.rs`, S14), not
by sharing code.

The only way a value reaches a motor is `set j = guard(x, j)`. The checker
refuses any other `set` at compile time (S1), and `Interp.motors` is
private: hosts get a read-only snapshot (`motors_ref()`). The runtime guard
checks: finite, inside `limits`, unit, the per-round ratelimit
(endpoint distance from the round's anchor and cumulative travel, each
allowed up to `cap + |cap|·1e-9 + 1e-12`), and AI provenance (the value may
only drive the joint it was proposed for, and a spent proposal is
refused). A reject returns a NaN sentinel; `SetMotor` then skips the
command and applies the robot's `hold` policy.

## 2. Evidence that exists today

| Kind | Where | What it shows |
|---|---|---|
| Unit and integration tests | 169 `#[test]` functions in `src/` and `tests/` (7 test files) | Each safety row S1–S18 in `SAFETY_CONTRACT.md` names its tests |
| Safety suites | `safety-tests/`, `safety-tests-v2/`, `adversarial/guard-probes/` | Danger programs that must be rejected (run by the gate) |
| Property smoke | `scripts/property_smoke.py` | Random programs against invariants I1–I11 |
| Mutation smoke | `scripts/mutation_smoke.py` | Checks that tests notice injected faults |
| Differential fuzz | `scripts/diff_fuzz.py`, `tests/m5_diff.rs` | Transpiled binary vs interpreter |
| Fault injection | `tests/fault_injection.rs`, `docs/FAULT_INJECTION.md` | Hostile hosts, bad C ABI input, long sessions |
| Benchmarks | `benches/hun_bench.rs`, `docs/BENCHMARKS.md` | Latency per round and per `Session::step` |

There is no formal proof of anything in the repository, and no formal
specification. The closest things are `SPEC.md` (prose) and the invariant
list in `AGENTS.md`.

## 3. Classification

The five classes asked for. "Verified" is used only in its strict sense:
a machine-checked proof about the code that runs.

### Implemented and verified

None. No part of HUN's implementation has a machine-checked proof. This
research adds proofs about a **model** of one part, and model-checking of a
hand-written **copy** of that part (see `prototype/README.md`). Neither is a
proof about `src/checker.rs`.

### Tested but not proven

Every row of `SAFETY_CONTRACT.md`, S1 to S18, is in this class. Each names
the tests that exercise it, and the tests were run by the gate. Examples
that matter for this research:

- S1 guard as the only motor path; S2 non-finite values rejected
  (`isfinite` fail-closed).
- S3 no rate ratchet within a round (endpoint and cumulative travel).
- S4–S6 AI provenance, read-back origin, consume-once.
- S12 `hold` behaviour, including D39 (`hold: zero` never zeroes a joint
  with `ratelimits`).
- S14 transpiled binary matches the interpreter on the corpus.
- S15 `Session` keeps state; S17 `min_period` (main only, D67).

### Implemented but not formally verified, with thin or indirect test coverage

- The transpiler's runtime copy of guard and hold (`codegen.rs`). Its only
  check is agreement with the interpreter on the corpus (S14). A shape the
  corpus does not contain is not compared.
- The ROS 2 node's freshness logic (`proposal_timeout`, receive time). It
  is in Python and, per contract N12, not covered by the Rust tests.
- The float epsilon in the rate check. Tests cover "exactly at the cap
  passes". Nothing documents which values the epsilon lets through beyond
  the cap. Kani shows that without the epsilon an accepted move can exceed
  `cap` in f64 (prototype result), so the epsilon is load-bearing.

### Planned but not implemented

From the code, `ROADMAP.md` and `SAFETY_CONTRACT.md`:

- Sensor staleness. No timestamp or age exists for sensor values anywhere
  in the runtime. A "stale sensor data" property cannot be stated, let
  alone proved, until the language defines what stale means (contract N5:
  host sensor values are trusted).
- Ageing of AI proposals (N2). A queued proposal stays valid until used or
  replaced.
- Index syntax (N6), several robots per program, C calls from HUN, external
  AI keys (N7).
- Milestones M6 (AI brain), M8 and M9 (`ROADMAP.md`): no code.

### Unknown or unsupported

- Timing. Deadlines are wall-clock measurements on a general-purpose OS;
  overruns are counted, not prevented (N4). Nothing about timing can be
  proved.
- The physical robot: e-stop, torque limits, driver behaviour (N4).
- Host code. In-process Rust or C code is trusted (N3).
- The Rust compiler, the standard library and the OS. Any proof about
  HUN's source assumes they are correct.

## 4. A finding from this audit: `hold: zero` can command a value outside `limits`

Found while writing the Lean model, then reproduced on the real runtime at
both `effe43d` and `d34edef`.

```
hun 0
robot r {
  joints: grip: m
  limits: grip: 0.02m..0.08m
  hold: zero
  reflex c() -> m { deadline 0.002s
    set grip = guard(0.5m, grip)
    return 0.0m }
  think p() -> dimensionless { deadline 0.1s return 0.0 }
  main { print(1) }
}
```

`hun-interp hz2.hun --json` (release build of `d34edef`) prints:

```
"motors_exact":{"grip":"0m"},
"reject_reasons":["line 7: joint 'grip' value 0.5 out of range [0.02, 0.08] (limits)"],
"hold":["HOLD(zero) grip=0.00m (reject)"]
```

The command is rejected (outside limits). Because the joint has no
`ratelimits`, `hold: zero` sets it to 0, and the joint, which had never
been commanded, now reports a motor value. 0 m is
outside 0.02..0.08 m. Through the typed API the same value appears in
`StepReport::commands`, the list the host is told to "send exactly" to the
motors (`src/safety.rs`, lines 34–36). In 2,000 generated cases, 227 ended
with the runtime's motor value outside the joint's limits. All 227 are
uncapped `hold: zero` joints whose limits exclude 0, and the value is 0 in
every one (248 cases had that configuration; the other 21 never saw a
reject).

What the code does is what SPEC §11 says: `hold: zero` sets uncapped joints
to 0. But other documents read as if this cannot happen:

- `scripts/property_smoke.py` I1: "every motor string must parse to a
  finite number in that joint's limit range". Its generated programs do not
  combine `hold: zero` with limits that exclude 0, so it never sees this.
- `SPEC.md` §12 (D61): a seed for an uncapped joint "is reported as a motor
  value, so it must be one `guard` would accept". A held zero is reported in
  the same place and is not one guard would accept.
- `src/safety.rs` line 35: "A joint that is absent from `commands` has
  never passed `guard`". The converse reading, that a joint present in
  `commands` has passed guard, fails here: `grip` never passed guard and is
  in `commands`.
- The checker (`checker.rs` line 712, `hir.rs` line 205) requires
  `lo < hi` but not `lo ≤ 0 ≤ hi` when `hold: zero` is declared.

The Lean model proves that this is the only way out of limits in the
modelled part (`trace_inLimits` needs exactly this side condition, and
`hold_zero_can_leave_limits` shows it cannot be dropped).

Whether this is a bug is a design question for the owner: either reject
such programs at compile time, or document that `hold: zero` means
"command 0, even outside limits" and change I1 and the D61 sentence. No
production code was changed by this research.

## 5. What the code says about verification cost

Measured or read, not guessed:

- The guard decision is about 40 lines of straight-line f64 arithmetic on a
  few values. It is the easy part to verify.
- It is not a separate function. It reads and writes the interpreter's
  `HashMap<String, …>` fields (`motors`, `rate_anchor`, `rate_travel`,
  `motor_origin`, the spent-episode set, `commanded_round`) inside a
  recursive `eval`. To check it with Kani, the prototype had to copy it.
  Running Kani on the real interpreter with one symbolic input did not
  finish in 25 minutes (CBMC at about 6.5 GB, still unwinding the parser and
  hash maps).
- The same rules exist twice (interpreter and transpiler runtime). A proof
  about one copy says nothing about the other.

## 6. Performance baseline (same machine, `d34edef`)

`cargo +1.100.1 bench --bench hun_bench`, raw output in
`prototype/results/bench-hun_bench-d34edef.txt`. Columns are min, p50, p99,
p99.9, max, mean.

| Case | p50 | p99 | mean |
|---|---|---|---|
| `round/pick` | 979 ns | 1.24 µs | 1.05 µs |
| `round/mujoco_pick3` | 2.95 µs | 5.61 µs | 3.29 µs |
| `round/arm3_sensor` | 3.97 µs | 6.47 µs | 4.10 µs |
| `session_step/pick` | 38.88 µs | 62.98 µs | 40.62 µs |
| `session_step/mujoco_pick3` | 41.49 µs | 69.40 µs | 43.07 µs |
| `session_step/arm3_sensor` | 46.93 µs | 72.75 µs | 46.26 µs |

The guard decision itself (prototype mirror, `guard_cost`) takes a median of
3.31 ns. That is about 0.3% of the cheapest round and under 0.01% of a
`Session::step`. These numbers come from one cloud machine; absolute values
will differ elsewhere, the ratio is what matters here.

Known performance limits, from `KNOWN_ISSUES.md` and the code: each run or
step hops to a 64 MiB worker thread (`on_big_stack`), the interpreter walks
the AST, and state is in `HashMap<String, _>`. The documented session-step
overhead of 25–40 µs matches the measurement above.
