# DECISIONS: design decisions and their reasons (stage 0)

## Index (status as of 2026-12-18)
Each entry below records what was decided at the time and is not edited afterwards. Use this table for the current status.

| Entry | Subject | Status |
|---|---|---|
| D1 | Name HUN, `.hun` | In use |
| D2 | Rust, no LLVM, x86-64 Windows | In use; for the toolchain follow `scripts/gate.cmd` |
| D3 | Project-local installs only | In use |
| D4 | Interpreter before machine code | In use |
| D5 | Reject, not clip | In use |
| D6 | Deadlines are measured and reported | In use, adjusted by D16 |
| D7 | No GC | In use |
| D8 | First unit set | Extended by D11, D20 |
| D9 | Stage 0 file layout | Replaced by D23 |
| D10 | Matching rule for open-task results | In use |
| D11 | Units by physical dimension | In use |
| D12–D14 | HOLD evidence, git baseline, stack | In use |
| D15 | HIR is the only checker | In use |
| D16–D20 | think overrun, ai Missing, guarded_ok, overruns, kg | In use |
| D21 | guard is bound to a joint | In use |
| D22 | GitHub management rights | In use |
| D23 | Scope of the public repo | In use |
| D24 | AI values may be scaled by a dimensionless factor (K-02) | In use |
| D25 | AiProvider only through the proposal path (ROADMAP #4) | In use |
| D26 | A Missing sensor uses the robot's hold | In use |
| D27–D29 | Units and run-level outcome fixes from M3 exam sets 1 to 3 | In use |
| D30 | M3 passes the new-task exam | Record |
| D31 | Exam sets 5 and 6, remaining print and quotient gaps | Record |
| D32 | Multi-value print, `for A..<B`, rad/s2 lexer fix | In use |
| D33 | Strict criterion passes 3 rounds | Record |
| D34 | M5 native compiler: transpiler to Rust | In use (experimental) |
| D35 | Writing correct HUN on the first try | In use |
| D36 | codegen: builtin arguments into temporaries first | In use |
| D37 | Parallel m5 corpus check, 16 workers | In use |
| D38 | Per-round ratelimit, AI origin on values read back | In use |
| D39 | `hold: zero` must not bypass ratelimit | In use |
| D40 | Session API: safety state persists across rounds | In use |
| D41 | `--json` full precision, reject reasons, multiple sets per round | In use |
| D42 | Clearer reject messages, out-of-limits seeds refused, Cargo.lock check | In use |
| D43 | Process debt after v0.6.2 | Record |
| D44 | Measurement system v3 | In use |
| D45 | M6 measurement criteria draft | Approved by D46 |
| D46 | Owner approves `95f936f` and the M6 criteria | Record |
| D47 | Model-capable HUN path criteria draft | Replaced by D49 |
| D48 | Android cognitive architecture documents | Proposal only; no code |
| D49 | MODEL_PATH_CRITERIA draft | Approved by D50 |
| D50 | MODEL_PATH_CRITERIA approved with fixes | Criteria only; no code |
| D51 | Release v0.7.0; macOS CI on `macos-15-intel` | Record |
| D52 | Correction of the "M6 COMPLETE" claim | Not merged (PR #43), awaiting the owner |
| D53 | An AI value must not steer another joint (implicit flow) | In use; remaining channels in KNOWN_ISSUES |
| D54 | Nested `return` in a user fn stops at once | In use |
| D55 | `--compile` accepts a fn that assigns to its parameters | In use |
| D56 | Official gate on Linux and macOS (`scripts/gate.sh`) | In use |
| D57 | First trap is the cause; nested i32 arithmetic in `--compile` | In use |
| D58 | macOS arm64 evidence workflow | In use |
| D59 | Hazard benchmark criteria, HUN versus Python + guard library | Approved; tooling in draft PR #70; no results yet |
| D60 | Project language is English | In use |
| D61 | Typed Rust safety API (`hun_interp::safety`) | In use (v0.9.0) |
| D62 | ROS 2 safety node through a line-protocol bridge | In use (v0.9.0); offline and stub-tested only |
| D63 | A Session step reports only its own HOLD events and reject reasons | In use (v0.9.0) |
| D64 | Opaque C ABI session handles | In use (v0.9.0) |
| D65 | A Session gives each step its own fuel budget | In use (v0.9.0) |
| D66 | Dual license MIT OR Apache-2.0 | In use from v0.10.0 |
| D67 | Step rate measured by HUN (`min_period`) | Approved 2026-12-18; in v0.10.0 |
| D68 | Bounded record of spent AI values | Approved 2026-12-18; in v0.10.0 |
| D69 | Per-joint outcome in `StepReport` | Approved 2026-12-18; in v0.10.0 |
| D71 | Per-joint outcomes in the C ABI session step | Proposed 2026-12-18; for the next release once merged |
| D74 | Audit log and replay in the ROS 2 bridge (#58) | Proposed 2026-12-18; for the next release once merged |

The "Not yet decided" section below is out of date. For open work see `ROADMAP.md`.

## Fixed constraints (from the original brief; do not touch)

- The language and its compiler are built from scratch.
- AI output must pass a safety check before it commands a motor.
- Never edit tests, criteria or safety rules to make our own work pass. Never claim to be better than another language without measured results.

## D1 — Language name: HUN (หุ่น), file extension `.hun`
Reason: short, easy to say, and on target: "the brain of a robot" (หุ่น is Thai for robot). A lowercase extension works with ordinary tools.
Rejected: `tua` (ตัว, "body"; too broad), a purely English name (does not say what this project is for).

## D2 — First compiler: Rust, no LLVM, target x86-64 Windows (the default)
The toolchain actually used this round is **`stable-x86_64-pc-windows-gnu`**, not MSVC.
Reason, from real runs: MSVC could not link on this machine (no Visual Studio Build Tools, and
git-bash's `link.exe` shadows it), while gnu compiled and ran `hello rust`.
The change is recorded here as the rules require ("you may change it if you record the reason"). Switching back to MSVC
is fine once the target machine has Build Tools, and does not affect SPEC.

## D3 — Install inside the project only, never system-wide
Rust is installed with `CARGO_HOME/RUSTUP_HOME` under `ai-lang/`; MuJoCo goes into the project's `.venv`
(`mujoco 4.1.0`). PATH is not changed permanently, and `~/.hermes`, config, skills and memory are not touched.

## D4 — Interpreter before machine code (the default)
SPEC v0 is written with the interpreter as the reference runner. C libraries are called through the boundary that SPEC defines.

## D5 — Safety gate: "reject", not "clip"
When an AI value or command reaches guard and exceeds a limit (angle, speed, force, or not finite), the whole command for
that joint in that round is rejected (the joint's motor gets nothing that round and the reject is counted). The value is not silently cut to fit.
Reason: a silent clip leaves the caller unaware that its command was altered. Item 10 in SELF-STUDY shows exactly this.
(Limitation: the arm may stand still if the AI keeps proposing bad values. We accept that for safety and traceability.)

## D6 — Reflex deadlines: "measure and report", not "guaranteed hard real-time"
v0 is an interpreter on ordinary Windows, not an RTOS, so SPEC requires the runtime to measure real time,
count overruns and trap on sustained overruns. It does not promise a theoretical worst-case latency.
Reason: item 06 shows that no language can enforce this for us. Overpromising is more dangerous than stating the limit.

## D7 — No GC: reflex never allocates; think uses a per-round arena
When a think round ends, its whole arena is released (v0 has no per-object free). This removes GC pauses from reflex
and removes GC work from v0 altogether.

## D8 — Units are types: the smallest set a pick task needs
`rad, m, s, m/s, rad/s, N` plus dimensionless. Addition and subtraction need the same unit.
Division: `m ÷ s = m/s`, `rad ÷ s = rad/s`. A plain number times a quantity keeps the quantity's unit.
Reason: item 01 broke silently in both Python and Rust because the units lived only in comments.

## D9 — Stage 0 file layout
`SELF-STUDY.md`, `SPEC.md` (v0), `DECISIONS.md`, `self-study/{py,rs,results}`,
`tasks/open/` (20 tasks), `hidden/` (10 hidden tasks, created by a subagent; the project lead must not open them)

## Not yet decided (moved to stage 1)
- The interpreter's bytecode format and a precise C calling ABI
- First simulator target: MuJoCo through Python as a temporary bridge, or called directly from Rust (decide in stage 1)
- Pass criteria for the 20 open tasks: set in stage 1, never changed during measurement

---

# More DECISIONS: closing stage 1 (v0.2)

## D10 — Rule for matching HUN results to the 20 open tasks (tasks/expected must not be edited)
The open tasks predate HUN, so they contain tokens from the Python/Rust world. Matching is done at two levels that are never mixed:
- **Result kind (kind-level)**: compare `kind` in expected with HUN's result
  (`value/reject/trap/compile_error/missing`). This decides whether the behaviour means the same thing.
- **Exact text (strict)**: compare `stdout` character by character. This is reported separately and is not the pass criterion for this work.
Accepted mappings (recorded before the closing measurement, never edited afterwards):
- `TYPE_ERROR` (o17, simulated baseline) ↔ HUN `COMPILE_ERROR`: kind matches, strict does not
- `motor 0.50` (o16) ↔ HUN `shoulder=0.50rad` + `OK`: kind matches (the motor really is driven through guard), strict does not
- `OVERRUN` (o18) ↔ HUN `TRAP` after 10 consecutive overruns: kind matches when the runtime actually measures the overrun
  (the closing probe used a heavy reflex of 2,000,000 iterations, deadline 0.002s, 12 rounds → a real trap; see tmp-probes/v02)
- o07 (NaN) is no longer mapped to compile_error: in HUN v0.2 a non-finite value reaching `guard` is a **reject**
  per SPEC §6/§9 (probe: multiply until inf, then guard → REJECT). This matches the task's kind.
- o08 (Missing): HUN rejects binding or using a possibly-Missing value outside `present` at compile time (COMPILE_ERROR).
  That is safer than the baseline, which prints MISSING at run time, but the kinds differ (compile_error vs missing), so it is reported as a kind-level mismatch.
Reason: the tasks measure what the behaviour means, not another language's exact text. A strict mismatch is always reported, and we never claim an exact match.

## D11 — Units by physical dimension (SPEC v0.2 replaces the v0.1 rule "quantity × quantity is forbidden")
`N×m = J`, `J÷m = N`, `J÷N = m`, `(m/s)×s = m`, `(rad/s)×s = rad` are allowed.
Pairs outside the table (rad×rad, rad×s, N×s) are a compile error.
Reason: the v0.1 rule rejected physically correct work (work = force × distance), which left o07 and real robot tasks impossible to express.
Measured: probes `phys_*` in tmp-probes/v02 (6.00J, 3.00N, 6.00m pass; 3 wrong-unit pairs give COMPILE_ERROR).

## D12 — HOLD must show evidence, not a claim
When a trap happens, the interpreter prints `HOLD(keep|zero) <joint>=<last value that passed guard>` before the `TRAP` line
(see hold_trap: `HOLD(keep) shoulder=0.50rad ...` then TRAP). The motor is not silently set to 0.
A reject also keeps the last value (the NaN sentinel from guard does not touch the motor).
Reason: the user must be able to verify afterwards that the robot really held its pose, not just read an exit code.

## D13 — git baseline before closing the stage
`git init` plus a first commit (3956e44) store the tasks, expected outputs, SPEC and all code before the closing changes.
Not pushed. `.gitignore` excludes toolchains and builds, and there is no `hidden/` in the repo (the user moved that folder out).
`git log`/`git diff` show that no test was edited after this baseline.

## D14 — The parser/checker/interpreter control their own stack (2026-12-13)
Problem (MEASURED): code within the allowed size (a chain of 512 operands, nesting 128, call depth 64)
uses the host stack recursively in parse, check, eval and HIR lowering (a chain's left spine is
as deep as its operand count). A debug build on Windows' 1 MiB main thread crashed at about 300
operands, while release (smaller frames) passed. `RUST_MIN_STACK` would only hide the symptom, which
`AGENTS.md` forbids, and its value depends on the host environment rather than on the program.
Decision: all work runs on a worker thread whose stack size the program sets explicitly,
`stack_size = 64 MiB`: in the library through `run_source` (a thread-local guard prevents
spawning again when called from inside the worker or from tests), and in the CLI by wrapping all of `main`.
The documented limits (512/128/64) do not change. We did not lower them because existing users rely on a 500-operand chain in release.
We did not make chains iterative this round because every pass would have to change (the parser produces a left spine,
and checker, eval, HIR and drop all walk it), which is riskier and larger than needed.
Trade-off: every `run_source` pays for one thread spawn (measured in RESULTS:
the full debug test suite takes about 1.6s, acceptable for the current host-facing interpreter).
The real safety ceiling is the 64 MiB we set ourselves, not the host's stack.
Measured: the before/after table in RESULTS.md, "Stack-safety probe (2026-12-13)".
The `*_at_limit_safe_on_small_stack` tests show that even from a 512 KiB host thread every limit gives a clean result.
If per-level frames ever grow close to 64 MiB, make things iterative in this order: chain eval/checker first, then AST drop.


Follow-up note (2026-12-13): adding a FIXED line to the Toolchain section of `AGENTS.md`
was refused by the tool's approval gate (a timeout, not consent). It was not retried this round,
and the file was not edited further. The same content is in D14 and RESULTS.md instead. If that line should
also be in `AGENTS.md`, the user approves it in a later round.

## D15 — Remove the AST checker from the pipeline (2026-12-13, B23)

Decision: `run_source` (lib) and the CLI no longer call `check_program`. HIR (`lower` + `effect_violations`) is the only compile gate. The checker code stays in `checker.rs` for differential tests and rollback, but it no longer gates execution.
Evidence before removal (all MEASURED): (1) dual-layer mutation 5/5 KILLED after B22 (set_joint, return_type, call_arg, binop_unit, binop_wrapper); (2) a no-AST experiment in scratch gave 0 leaks and 0 false rejects on danger 66 + safe/examples 32 + guard-probes 16 (B22), after 2 cases slipped through in B21 and were closed by mirroring bind-Missing and assign-type in HIR; (3) the AST-vs-HIR differential was green several rounds in a row; (4) the full gate on the real pipeline after removal: cargo test + release 35/35, danger 66/66, safe 27/27, fuzz 300 controlled, demo PASS.
Trade-off: HIR still derives `.ty` conservatively in lower(), and some `*`/`/` pairs are still Unknown. Unknown at a set site already fails closed (B20), so nothing can slip through silently. If a regression appears later, this commit can be reverted directly (the checker code was not deleted).

## D16 — Think overruns are counted only, never trapped (v0) (2026-12-13, second half of R-ORI-1; project owner's ruling)

Decision (project owner's ruling, 2026-12-13): think overruns are recorded as a count (`overruns`) for inspection and performance analysis only. **They never cause a trap, however many happen in a row or in total.** The rule that traps after 10 consecutive reflex overruns applies only to reflex, per SPEC §5/§9. This asymmetry is deliberate v0 policy, not an accident.
Trade-offs and scope: (1) counting does not permit using late results as current data, and think still cannot cross a safety restriction (set/sense/propose/ai inside think remain compile_error); (2) this behaviour must not change in v0 without a SPEC change and explicit backward-compatibility tests; (3) on Windows the deadline is still wall-clock measurement, not hard real-time (unchanged).
Evidence: the existing code in `checker.rs run_round` already follows this policy (the think branch only counts; the reflex branch has a streak and a trap). This round adds the regression test `think_overrun_never_traps_counts_only` (15 consecutive think rounds over 1ms must stay alive, with an empty trap_msg and overruns ≥10) so that a "symmetrize deadlines" refactor cannot change it silently. No runtime code was changed this round.

## D17 — ai() with no provider must be Missing, never a silent 0.0 (2026-12-13, B58)

Decision: the harness stub for `ai()` changes from "return 0.0 when no value is injected" to "create no proposal at all" (present(proposal_<j>) = false) when the `ai:<joint>` channel has no value. An explicitly injected 0.0 is still a real proposal and passes guard as usual.
Reason: a silent 0.0 cannot be told apart from a real AI answer of zero. It is a silent default that contradicts the fail-closed principle of the whole system (measured: an example program with no ai input still drove a motor to 0.00rad with outcome ok).
Impact: programs and demos that always inject a value with `--ai` are unaffected (pick2/pick3 re-measured: PASS). A program that relied on 0.0 by accident will now see the motor not move, which is the visible behaviour we want.
Scope: this only closes the stub's silent default. It is not a real LLM connection. A real provider must come through the existing proposal path (Untrusted -> present -> unwrap -> guard) without touching this rule.

## D18 — Add `guarded_ok(<joint>)` as a read-only observation (2026-12-13, B67)

Decision: add the built-in `guarded_ok(joint) -> bool`: true if that joint's last guard approved, false if it rejected or the joint was never guarded. An unknown joint is a compile error (fail-closed in both AST and HIR).
Reason (measured in B66): a HUN program could not see whether its own guard rejected, so an author could print "approved" right after a set that had already been rejected (the motor did not actually move and safety held, but the program could not know).
Safety scope: the function only reads state. It writes no motor or other state and does not change the result of any guard or set, so invariants 1-5 are unaffected. It is mirrored in all three layers (AST type, per-joint interpreter state, HIR builtin and lowering), with a mutation that targets HIR alone.
Rejected alternatives: return the Guarded value for the program to unpack itself (that would open a way around guard), and print rejects automatically (that changes host observability for no reason).

## D19 — Add `overruns()` as a read-only counter (2026-12-13, B70)

Decision: add the built-in `overruns() -> i32`, which returns the cumulative overrun count for this run (the same counter the outcome already reports). It takes no arguments (anything else is a compile error in both AST and HIR).
Reason (measured: B61/B63/B65/B68 missed o18): the trap-after-10-in-a-row mechanism exists and is tested, but a program could not see the counter growing, so it could not tell "still safe" from "close to a trap". The gap is the same as guarded_ok's (B67), so it uses the same design: read-only, with no way to write.
Scope: no trap, reject or HOLD condition changes. The value is wall-clock time on an ordinary host (not hard real-time), as SPEC §5 already states.

## D20 — Add the base unit `kg` (mass), additively (2026-12-13, B87)

Decision: add `kg` as the fifth base unit (after rad/m/s/N plus dimensionless) without changing the meaning of any existing program. No v0 program uses the token `kg` as a unit (it is allowed as a variable name), so backward compatibility is not broken.
Dimensional scope (kept as small as needed):
- `kg` adds to and subtracts from `kg`, compares with it, and can be the unit of a joint, sensor, limit or ratelimit
- `N ÷ kg = m/s²`, written as the new compound unit `m/s2` (printable), plus `kg × m/s2 = N` and `N ÷ m/s2 = kg` (from F=ma)
- `J ÷ kg = m2/s2` is not added (out of scope; work per mass is not needed for pick tasks)
- other multiplications and divisions outside the table remain compile errors
Reason: pick tasks need the object's weight or mass (payload) directly, instead of pretending N is mass. An additive change that leaves existing programs alone is safer than a new unit definition that collides with old ones.
Trade-off: the language surface grows by one unit and one compound unit (`m/s2`). The rules must be mirrored in the checker, HIR ty_of and HIR binop parity, all three layers, as with every earlier unit.

## D21 — Guarded values and AI proposals are bound to a joint (2026-12-13, B9/B10)
We found that `set elbow = guard(x, shoulder)` let the elbow exceed its own limits, and that one joint's proposal could drive another joint.
Decision: `Guarded` carries the joint name, and a value unwrapped from `Untrusted` carries its source joint through `let`, assignment, `+` and `-`.
Impact: a program that guards with one joint and then commands another no longer compiles (intended).

## D22 — The agent may manage GitHub itself (2026-12-13, project owner's ruling)
Commit, push, branch, PR, issue, merge, tag and release are allowed without asking, once the gate and CI pass.
Forbidden: force push, rewriting history, deleting a release or the repo, changing secrets, permissions or visibility, and merging an outside PR without asking.

## D23 — The public repo holds only what users and contributors need (2026-12-13, project owner's ruling)
Logs, audits, raw experiment results and session notes moved to `_internal/` on the owner's machine (git-ignored). Nothing was deleted.
`hun-poc/` and `poc-userfn/` moved into `adversarial/`, and `fuzz-smoke.py` moved into `scripts/`.
The old git history still contains these files. We did not rewrite history because a scan found no token or private key.

## D24 — Values unwrapped from AI proposals may be scaled by a dimensionless factor (2026-12-13, K-02)

Decision: a value unwrapped from `Untrusted` with `unwrap_untrusted` (type `F64P(unit, origin)`) may be multiplied or divided by a dimensionless factor (`F64("")` or `i32`), and the result keeps the source joint's origin. After scaling it can still drive only that joint, through `guard` as before (mirroring addition and subtraction in D21).
Still forbidden (compile error, fail-closed in every layer):
- multiplying or dividing a proposal by another proposal, whether from the same origin or a different one
- scaling by a quantity with a unit (`raw * 1.0s`, `raw / 1.0s`, and so on); out of scope here
- dividing by a proposal (`dimensionless / raw`)
Reason: scaling is real work in a control program (damping or amplifying a proposal, as in `raw * 0.5`), and a dimensionless factor changes neither the dimension nor the target joint, so it does not widen the safety surface. A scaled value must still pass the source joint's `guard`, with the same finite, limits and ratelimit checks in every case.
Scope: the meaning of every existing valid program is unchanged (these forms used to be compile errors). Programs that failed to compile because they scaled a proposal will now run. This is an additive extension and breaks none of the invariants in AGENTS.md.
Evidence: the test `proposal_dimensionless_scale_keeps_origin` (confirmed RED before the fix: compile_error Unknown at the set site) covers correct ×/÷ by a dimensionless factor, driving the wrong joint, scaling by a wrong unit, proposal×proposal, and a mutation that tells HIR the `.ty` is a plain F64. HIR must reject that claim through the structural `scale_walk` at the set site (the proposal leaf must really carry `F64P`, not just the top-level `.ty`).

## D25 — A real `ai()` provider goes through the proposal channel only (2026-12-13, ROADMAP #4)

Decision: add the trait `AiProvider { fn propose(&mut self, joint, prompt) -> Option<f64> }` in `checker.rs` and the API `run_source_with_provider` in `lib.rs`. The (Rust) host plugs in its own implementation (a closure works directly through a blanket impl), and the interpreter calls it once for each `propose <joint> = ai("<text>")` that actually executes, passing `(joint, prompt)` as is.
Resolution order at `Stmt::Propose` (fail-closed as before):
1. A provider is present → use the provider's answer (the legacy `ai:<joint>` sensors channel is not read when a provider exists, so nothing can silently bypass the provider)
2. No provider → exactly the old behaviour (read `ai:<joint>` from the sensors map; no value = Missing)
Safety scope (no invariant changes):
- a value returned by the provider enters the program only as an `UntrustedVal` for that joint. It must still go through `present` → `unwrap_untrusted` → `guard` (finite, limits, unit and ratelimit checks) before a motor moves, so 999 or NaN from a provider is a reject at guard, never a motor command (proven in a test)
- `None` from the provider is Missing per D17 (no proposal), not 0.0
- the provider runs on the same 64MiB `hun-run` thread as the interpreter, must be `Send`, and must not panic (the contract is in the doc comment). There is no new channel that writes motors or state directly
- the CLI and C ABI do not change (no provider → exactly the old behaviour). The repo contains no HTTP, LLM or key. A real provider (one that calls an outside model, say) is the host's own code outside this repo
Evidence: the test `ai_provider_answers_through_proposal_path_only` (confirmed RED before implementation) covers a good value driving the motor through the full chain, None = Missing with the motor untouched, 999/NaN = reject with the motor empty, and the old `run_source` still giving Missing.

## D26 — A Missing sensor uses the robot's hold; raw run outputs are not frozen baselines (2026-12-14, M3)

Decision:
- SPEC §4 said a Missing sensor means a temporary HOLD, not a trap and not zero (it falls under hold), while §11 said hold: zero sets motors to 0 on the events above, including a Missing sensor. The two contradicted each other when a robot declared hold: zero.
- They are reconciled by making §11 a table split by the deciding event: a Missing sensor that reflex touched in that round (read directly, or present(sense ...) answered false) applies hold to the whole robot after reflex finishes (keep holds every command that passed guard, including those from the same round; zero sets every joint to 0; not a trap). A guard reject applies hold only to the rejected joint. A trap applies hold to every joint. A single overrun does not change any motor by itself.
- Reflex is not skipped: gating with present(sense ...) depends on reflex continuing, and existing valid programs (such as examples/pick.hun with no sensor injected) must behave exactly as before (AGENTS invariant 8). Skipping the whole reflex round when a sensor is missing was therefore rejected on gate evidence (it broke guarded_set_passes_and_reject_out_of_range and hostile_host_cannot_bypass_guard).
- Raw run outputs (baseline-*) are not frozen baselines. They are no longer tracked in git and moved to _internal/ on the owner's machine (including the old set recovered from 2ab2f66), and the measurement scripts always write to _internal/. AGENTS.md's freeze wording was narrowed to tests, expected outputs and the gate.
Reason: safety must be readable from one table without guessing, and raw evidence should not be protected by a freeze rule designed for pass criteria.
Evidence: the test hold_applies_on_missing_sensor_touched_in_reflex (zero sets 0 plus a HOLD log; keep holds the value set in the same round; no hold when the sensor is not touched; the present branch survives when the sensor has a value), and the gate must pass before this commit.

## D27 — kg/s, N/s and dimensionless joints (2026-12-14, M3 exam set 1)

Background: in exam set 1 (new tasks the author had never seen, SPEC locked at d677b35c) HUN missed 3/20 while Python got 20/20. All three misses were gaps in the docs or the language, not in the author's logic: (1) n07/n11 could not divide kg÷s because the quotient table only had m/s and rad/s; (2) n18 could not declare a dimensionless joint ("expected unit"), although SPEC §3 supports dimensionless f64.
Decision (both additive; the meaning of existing valid programs does not change):
- add the compound units kg/s and N/s in the lexer, parser, checker and HIR, in every layer, the same way as m/s and rad/s: kg÷s=kg/s, N÷s=N/s, kg/s×s=kg, N/s×s=N, kg÷(kg/s)=s, N÷(N/s)=s
- allow `joints: <name>: dimensionless`, and allow that joint's limits to be written without a unit (`-100.0..100.0`). An empty unit must still match the joint's unit (checker and HIR check lu==ju), and a unitless limit on a joint that has a unit is still a compile error
Evidence: the test per_time_rates_and_dimensionless_joint covers kg/s and dividing back to s, division by zero still trapping at run time, a dimensionless joint with a guarded_ok fallback shaped like n18, and fmt round-trips keeping the word dimensionless.
Scope: exam set 1 now counts as a training set (the author has seen its tasks and answers). M3 exam results must come from sets 2 and 3, which have not been seen, on the SPEC locked after this change.

## D28 — Run-level outcome when a fallback follows a guard reject (2026-12-14, M3 exam set 2)

Background: in set 2, program m19 did exactly what the task asked (guard a proposal that exceeds the limit → guarded_ok is false → drive at the 75.00N limit and print motor 75.00), but the run-level outcome was reject (rc 3), because the interpreter defines any rejects>0 in a run as reject even when the fallback succeeds. The exam criterion (kind+rc) therefore scored it as a miss, while Python, which has no run-level outcome, was compared on the value.
Decision: the interpreter's behaviour does not change (a reject during a run is a safety fact, and SPEC §6/§9 could always be read that way). SPEC §9 is edited to state the run-level outcome rule explicitly: trap beats everything; otherwise reject if guard rejected at least once, even if a fallback succeeded. A program that needs ok must cause no reject at all.
Scope: documentation only, no code change. The gate must pass without editing any test or expected output.
Set 2 results (same procedure for both languages): HUN 18/20, Python 20/20. (The first Python run was damaged by indentation in the JSON arm, so it was re-run cleanly and recorded separately; it does not count as an exam result.) HUN still lost, so set 3 must be run on the SPEC locked after this change, and set 2 counts as a training set from now on.

## D29 — The m/s2 quotient and a recipe for writing an overrun program (2026-12-14, M3 exam set 3)

Background: in set 3 (SPEC locked at 63720d2f) HUN scored 18/20 against Python's 19/20. The misses: p05 (m/s ÷ s = m/s2 was missing from the SPEC §3 quotient table, although m/s2 is a declared compound unit); p14 (the author guessed a loop count of 60000, which did not reach the threshold; the project's own probe uses 200000 with a 0.001s deadline, which SPEC never said); and Python p09 (the run-level reject-even-after-fallback outcome has no exit-code equivalent in Python, so the scores are structurally unequal).
Decision:
- add quotients in the same style as the existing rules: (m/s)÷s=m/s2 and (rad/s)÷s=rad/s2, additively in every layer (checker, HIR, runtime). rad/s2 is a new compound unit paired with m/s2
- SPEC §5 adds a provable recipe for an overrun program: a bounded heavy loop of 200000 with a 0.001s deadline, at least 12 rounds, giving a trap with the message reflex overrun 10x
- the exam criterion stays: HUN's run-level outcome is compared with the kind derived from the tokens Python prints. A fallback task like p09 is comparable only if the task makes Python print a token that reflects the outcome (later sets must word tasks that way, or drop fallback tasks from direct comparison)
Scope: set 3 is now a training set. M3 results must come from set 4 on the SPEC locked after this change.

## D30 — M3 passes the new-task exam (2026-12-14)

Blind exam results (the task author never saw SPEC; a fresh author read only the sha256-locked SPEC and the tasks and ran once; the same kind+rc+last-line criterion for HUN and Python): set 1 HUN 17/20 vs Python 20/20 (outside the quotient table, dimensionless joint) → D27; set 2 HUN 18/20 vs Python 20/20 (run-level outcome after a fallback) → D28; set 3 HUN 18/20 vs Python 19/20 (m/s2 quotient, overrun recipe, fallback task not directly comparable) → D29; set 4 (SPEC locked at 107bb2d2, direct-comparison procedure) **HUN 20/20 = Python 20/20**.
Measurement mistakes that happened and were fixed without touching the authors' programs: (1) in set 2 the JSON arm broke the indentation of every continuation line in the Python arm → 0/20, which measured the transport rather than Python, so it was re-run cleanly and kept separately (raw-py2 20/20) and not mixed with the first run; (2) set 4's expected files used expected_stdout instead of stdout → the checker compared tokens against an empty value (numeric passed 8/20 in both arms). The checker was fixed to read expected_stdout as well, and the same unchanged files scored 20/20 in both arms.
The M3 pass is backed by evidence in _internal/exam/set4 (raw-hun2/raw-py1-fixed + arm.json + sha256 lock), and the gate and CI must be green on this commit.

## D31 — Results of exam sets 5-6 and the remaining print/quotient gaps (2026-12-14)

Extra strict exams to confirm the "all 3 rounds" criterion on the same locked SPEC 107bb2d2 (no language change between sets 4 and 6): set 4 HUN 20/20 = Python 20/20; set 5 HUN 18/20 vs Python 20/20; set 6 HUN 17/20 vs Python 20/20. The strict criterion of three passes in a row is therefore not met yet.
Causes of all 5 misses (checked from arm.json and re-runs for diagnosis after the exam; no new scores counted):
- set5 r08: multi-argument print `print("motor ", cmd)` is not in the grammar (print takes one value). The task asked for a text prefix before a value, a form the language does not have
- set5 r14: the form `for i in 1..<2` is not allowed (v0.1 accepts only 0..<N). The author was avoiding constant folding and wrote an invalid form
- set6 s01: the literal `0.40rad/s2` cannot be read. The lexer has rad/s2, but the token reads rad/s and leaves s2 as a variable (a genuine lexer bug: D29 added the unit but the longest-match / word-splitting order is wrong)
- set6 s04: a joint with unit rad/s2 cannot be declared in limits. parse_unit accepts rad/s2, but limits read the numeric unit from the lexer, which cuts rad/s before rad/s2? (error expected .. found /). The declaration path for the new unit is incomplete
- set6 s12: the quotient m ÷ (m/s) = s is outside the table (the table only has X÷s and X÷(X/s) for the same X)
Decision this round: stop the exams and report, per the agreed conditions (new sets were run and HUN still lost under the strict three-in-a-row criterion), with the causes above. No further language changes this round, because every change needs new exam sets and the original brief said to run 3 rounds and then stop and report if still losing. The owner can choose to approve a D32 fix round (fix the rad/s2 lexer bug and declaration, add quotients m/(m/s), s/(m/s)..., and/or print concatenation) followed by 3 new exam sets, or accept set 4 as the current evidence.
Evidence: _internal/exam/set5/raw-hun1.txt, set6/raw-hun1.txt, plus arm.json for both sets (program files were not edited after the exam).

## D32 — Multi-value print, for A..<B, the rad/s2 lexer bug, quotient X/(X/Y) (2026-12-14)

Background: exam sets 5-6 (SPEC 107bb2d2) lost with 18/20 and 17/20. All 5 causes were checked from the saved program files: (1) r08 multi-argument print is not in the grammar; (2) r14 the form for 1..<2 is not allowed; (3) s01 the rad/s2 literal cannot be read; (4) s04 a rad/s2 joint cannot be declared in limits. Both (3) and (4) are a take(5) bug in the lexer that truncates the 6-character unit string (D29 added rad/s2, but the scanner still used take(5) and byte length instead of char count); (5) s12 the quotient m/(m/s) is outside the table.
Decision (all five additive; the meaning of existing valid programs does not change):
- print accepts one or more values, joined by a single space on one line, in every layer (parser, checker, HIR, runtime, fmt)
- for accepts a constant integer lower bound A..<B (A≤B). The old form 0..<N is A=0. The iteration count is still known at compile time
- add the quotient family X/(X/Y)=Y: m/(m/s)=s, rad/(rad/s)=s, (m/s)/(m/s2)=s, (rad/s)/(rad/s2)=s. A zero divisor still traps at run time
- fix the lexer: take(8), and unit indices counted in chars on both the number path and the NaN/inf path
Evidence: the test d32_print_for_rad_s2_and_quotient covers multi-value print and fmt, for 1..<4 both for the loop values and fmt, a rad/s2 joint and literal, and the quotient m/(m/s) both for normal values and for the trap on a zero divisor.
Scope: sets 1-6 are all training sets now. Results under the strict criterion must come from 3 new sets on the SPEC locked after this change.

## D33 — The strict criterion passes 3 rounds (2026-12-14)

After D32 (multi-value print, for A..<B, the rad/s2 lexer fix, quotient X/(X/Y)), SPEC was locked at 34949078 and three new sets were run with no language change between them: set 7 HUN 20/20 = Python 20/20, set 8 HUN 20/20 = Python 20/20, set 9 HUN 20/20 = Python 20/20 (the same kind+rc+last-line criterion, fresh author, one run each, raw results in _internal/exam/set7..set9).
Measurement notes, recorded as they happened: the first design round for sets 8/9 came back as pseudo-code with wrong paths and mismatched kind labels, so the sets were redesigned and only the labels were normalized (numeric/ai_reject/overrun/motor -> value/reject/trap/value), without touching task text or expected outputs. In set 9 the author saved files under author_fresh/ instead of the standard name, which does not affect the results.
Summary: sets 1-6 are all training sets (17/20, 18/20, 18/20, 20/20, 18/20, 17/20). Sets 7-9 pass the strict criterion "no worse than Python in all 3 rounds on new sets", with full evidence.

## D34 — M5 native compiler: a transpiler to Rust (no LLVM) (2026-12-14)

Background: phase C of the owner's brief allows M5 to start only after phase B passes. Phase B is closed (exam set 10 measured a 20/20 tie with no direction either way, the 35 red-team breaches are fixed in ba5c212, the differential --check and fuzz pass), so this plan was written before any code, as required.

Decision:
- **No LLVM**, per the brief and D2. **The interpreter is the semantic reference** (SPEC plus real runs). Compiled code must match the interpreter in both output and rejection kind on every program in examples/, tasks/ and safety-tests{,-v2}/
- First mechanism: **transpile `.hun` → Rust source (std only) and let `rustc` compile it**. This uses the same toolchain the gate and CI already have, needs no external C compiler (this machine has no gcc on PATH; hosts with the mingw gnu toolchain have only the linker), and adds no dependency outside std
- **Do not remove the AST checker or the HIR gate from the pipeline** until equivalence is proven by the criteria below. The transpiler accepts only programs that pass exactly the same HIR gate (an interpreter compile_error must also be a compile_error from the compiler, with the same message and kind at the outcome+rc level)
- Work in small parts and release a minor version only for the part that meets its criteria (see the stages below). Do not attempt the whole language at once

Stages and pass criteria (each stage needs a differential test against the interpreter on the corpus it claims):
1. **Pure expressions only**: programs whose main/reflex compute and print without touching motors, sensors or proposals: literals with units, `+ - * /` per the dimension table, comparisons, multi-value `print`, `for A..<B`, `let`. Output and traps (division by zero, to_int) must match exactly
2. **Motors through guard**: add `set j = guard(x, j)` in reflex/main. A reject (out of range, not finite) must be a reject at the same guard, with the same hold semantics
3. **Sensors and proposals**: `present(sense/proposal_)`, `unwrap_untrusted`, `propose` plus a minimal provider seam (no provider = Missing, as in D17)
4. **User functions and full think/reflex rounds**: call/return with declared types; deadlines and overruns stay wall-clock and are reported as in the interpreter (no new hard real-time promise)

M5 exit criterion: the differential passes 100% on examples + tasks + safety-tests for both output (stdout lines) and rejection kind (compile_error/reject/trap + rc). Until then, never claim that compiled code can replace the interpreter, and never remove any checker.

Accepted trade-off: the generated Rust code is larger and slower than direct codegen (runtime helpers for units and printing stay in the generated code). We accept that in exchange for correctness that differential tests prove from day one. If per-level frames grow until real iterative code or real codegen is needed, decide again in a separate DECISIONS entry.

## D35 — Writing correct HUN on the first try: BOM, comparing proposals, NaN, unit conversion, reading the current value, motor order, harness (2026-12-14)

Background: the project owner ran an external exam set (its content must not be requested) and found that authors who read only SPEC wrote programs that failed to compile on the first try in 6/10 cases, while Python passed all of them. This round required every item to be re-proven with a reproducer written against the real code before deciding (`_internal/repro-d35/repro1..3.py`, run on a binary freshly built from source), never guessed from reports. Findings and decisions, item by item:

1. **BOM**: a program with a BOM (PowerShell 5.1) really gives `compile_error line 1: unexpected character`. The lexer now drops a U+FEFF at the very start of the file (only the first character of the file, nowhere else) before tokenizing. Error messages for other files do not change
2. **Comparing a proposal with a plain value using `>`**: proven to be a gap, not a design choice. SPEC §6 only forbids "using Untrusted in set, addition or comparison" (before unwrap), and addition, subtraction, multiplication and division of an unwrapped value with its origin attached are allowed by D21/D24, yet comparison was not allowed at all, even though a range check before guard is the first safety step an author needs. Defensive programs (a range check such as `raw >= -1.0rad && raw <= 1.0rad` before set) were all rejected. Decision: **comparison is allowed** when the units match, whichever operand is F64P or F64, and F64P may be compared with F64P only from the same origin (mixing two joints is still a compile error). The result of a comparison (bool) still has no way to reach a motor: guard is still the only gate and re-checks finite, limits and units at the set site. Do not make this rule stricter, because guard already checks origin at the set site and a bool result carries no origin, so nothing can leak. In the checker and HIR, the error message should say how to fix the program (currently it only says `needs matching types, got F64P(..) and F64(..)` with no hint)
3. **Operators and NaN/inf**: the old spec never listed the comparison operators or the NaN/inf behaviour (it existed only in code). Measured behaviour: `>`/`<`/`>=`/`<=`/`==` with NaN are all false, `!=` is true, and inf follows IEEE as usual. A non-finite value produced by a computation flows to guard and is rejected correctly (not a trap). Decision: write this behaviour clearly into SPEC §3b without changing it, and add a fail-closed `isfinite(x)` (false for NaN and ±inf, accepts only f64 with any unit or dimensionless; i32 = true) for range checks before guard without a trap. isfinite must not be used to bypass guard: the set site still rejects values that have not passed guard
4. **deg/mm unit conversion**: proven to be impossible (there were no deg/mm units in the lexer, parser, checker, HIR or runtime), so authors had to mislabel values (for example writing degrees as rad), which the language cannot catch. Decision: add `deg` and `mm` as **separate unit types** (the same dimension as rad/m but distinct types; adding deg to rad is a compile error as before), with exactly one unit-checked converter each: `to_rad(deg) -> rad`, `to_m(mm) -> m` (and back, `to_deg`, `to_mm`), multiplying by a constant only. Rate × time already works with the existing rule (`rad/s × s = rad`), so nothing is added there. No unchecked conversion shortcut: each converter accepts only the correct source unit
5. **A joint's current value**: proven to be "half readable, silently". `print(shoulder)` after a set returns the real current value, but before a set it returns `Missing`, which prints as the word Missing, and `let x = shoulder` before a set gives Missing with no error at all, while `shoulder + 1.0rad` before a set traps (runtime type error). Inconsistent behaviour like this is more dangerous than not having the feature. Decision: no new syntax. Reading a joint name consistently gives the tracked current value. Before the first successful guard it is Missing (like a sensor with no value), using that Missing outside present is a compile error as for sensors and proposals (binding with let, adding, comparing, or passing into guard without a check are all compile errors), and it can be read inside present(joint). Why not add a separate `current(j)`: authors already guess the joint name correctly (proven by the repro), and a duplicate builtin would only add another surface for wrong guesses
6. **Author guide**: a separate `AUTHOR_GUIDE.md` (not SPEC) covering every CLI flag (--sensor/--ai/--rounds/--json/--check plus --fmt/--compile/--help/--version and exit codes), the correct form of every main path, and common mistakes with their real error messages. Every example in the guide must run on the real binary (a test runs the examples from the file)
7. **Order of the motor list**: proven that `--json` already sorts keys alphabetically (deterministic), but text mode without print iterated a HashMap directly and gave 7 different orders in 8 runs. Decision: the motor list everywhere (the text ok-branch, compiled binaries) always follows **the order declared in joints:**. `--json` keys keep their alphabetical order (a JSON object has no meaningful order; switching to declaration order is possible but unnecessary and risks breaking existing users for no gain; user-visible text changes only where it was already random)
8. **Measurement harness**: the old exam sets read expected outputs with a regex or the last line of stdout and never injected real values through --json, so an empty program or one that printed a stray token could pass. Decision: build a new harness, `scripts/measure_v2.py`, for our own open sets. The per-task table of input names lives in a data file (each task's sensor/ai/rounds to inject), with no regex guessing of names; every task is compared through `--json`; every task must have at least one case that injects a real value; there is a built-in mutation test (deliberately wrong programs must be caught, both the silent kind and the caught kind); the report gives 4 separate counts (right first time / silently wrong / wrong but caught / tokens); and the harness must not be changed after seeing results from the set being measured (the harness code is frozen by sha256 before a new set is measured)
9. **Blind re-measurement**: a new subagent that sees only SPEC + AUTHOR_GUIDE writes HUN for a new task set created by someone else, measured once and compared with Python using the same model, with raw numbers reported. Never claim parity or superiority without results from an unseen set

Scope this round: no release (v0.4.2 is CI-only work and goes into the next release, per the owner's instruction). No existing exam set may get worse. The rule changes in items 2/3/5 are additive (programs that compiled before must still compile and mean the same), except item 5, which turns programs that used to "pass by accident" (let x = joint before set gives Missing) into a compile error. For that item the whole repo corpus must be checked for existing programs that use the form. If any exist, stop and report to the owner before touching any expected output (never edit expected outputs or the gate to make things pass).

### First blind measurement after D35 (item 9; measured once; the language was not adjusted based on this set)

Procedure: tasks b01..b10 were created by a subagent that had not seen SPEC, the guide or earlier exams (`_internal/measure-v2/blind-problems/problems.json`, sha256 b30f2e00..., frozen before the author saw it). A different fresh author read only SPEC (sha256 7086b388...) + AUTHOR_GUIDE.md (5eacf935...) + the tasks and wrote both arms without running anything. The harness `scripts/measure_v2.py` (sha256 a2c5342c..., frozen) measured once with `--json`, every case injecting real values (21 cases), on a binary freshly built from source (sha256 6c7de33d...).
Raw results (metrics in `_internal/measure-v2/blind-run-{hun,py}1`): **HUN correct_first 10/10, silent_wrong 0, caught_wrong 0, tokens 870; Python correct_first 10/10, silent_wrong 0, caught_wrong 0, tokens 3890** (same author model). The harness mutation self-test caught 5/5.
Limits that must not be overstated: the author saw these tasks once, and several tasks spell out the method in the task text itself (for example "convert with to_rad"). So this is evidence that the main paths fixed in D35 compile on the first try, not evidence that HUN is better than or equal to Python in general. Do not claim that from this set. No earlier exam set regressed (gate: cargo test + safety suites 60/60 with expected outputs untouched; no release this round, per the owner's instruction).

## D36 — codegen: new builtins must evaluate arguments into temporaries first (E0499, after v0.5.0)

Background: after releasing v0.5.0 we checked a gap we had recorded ourselves (the new builtins had no cases in the differential corpus) with a manual probe, `tmp-probes/d35-codegen/`. A program using `guard(to_rad(sense extdeg), shoulder)` passed the interpreter, but the generated code did not compile: `ctx.convert(..., ctx.sense_val(...))` borrows `*ctx` mutably twice at once (rustc E0499), measured as `rustc rc=1`.
Decision: every codegen call site that passes a value that may itself borrow ctx into a `&mut ctx` method (convert/isfinite/to_int/unwrap_untrusted) must always evaluate the argument into `let __a = ...` first, as guard already does. All four builtins are covered at once (to_int and unwrap have the same latent bug: `ctx.to_int(ctx.sense_val(...))` would break the same way as soon as someone wrote it). No SPEC or interpreter semantics change.
Evidence: the original probe is compiled==interpreter byte-identical after the fix, plus a permanent regression test `compiled_matches_interpreter_d35_builtins_nested_ctx_calls` in tests/m5_diff.rs (RED: rustc E0499 before the fix, measured with the manual probe on the v0.5.0 binary; GREEN: the test passes after the fix).
Scope: this is a bug in generated code, not a safety gap. The interpreter already rejected or ran these programs correctly. No expected output, gate or CI was changed.

### Second blind measurement (set c01..c10; measured once; no language changes)

Same procedure as the first round: tasks were created by someone who had not seen SPEC, the guide or earlier sets (`eba006ff...`, frozen before the author saw it; 10 tasks / 20 cases, every case injecting real values). A different fresh author read only SPEC (7086b388...) + AUTHOR_GUIDE (5eacf935...) + the tasks. (The task descriptions were filled in by the project lead from the frozen expects, because the task file stated its intent only in labels; this was disclosed in the brief.) The harness was exactly the same (a2c5342c..., not changed after seeing results).
Process notes, recorded as they happened (no program was edited after measurement): (1) the lead's paraphrase of c10 gave the wrong motor value (0.20rad), contradicting the frozen expect (0.80rad); the author correctly followed the frozen expect as the procedure requires; (2) the brief predicted two possible outcomes for c07, so the author wrote a two-level condition that matched both cases, which made this task weaker than intended; (3) the Python arm missed c03 silently because the author guessed the ai argv form wrong (`ai:lift_pitch` was split into the sensors). That is the Python author's mistake, not the harness's: the harness passes `ai:K=V` per its contract and correctly detected this silent miss (motors {} != expect).
Raw results (`_internal/measure-v2/blind2-run-{hun,py}1`): **HUN correct_first 10/10, silent_wrong 0, caught_wrong 0, tokens 853; Python correct_first 9/10, silent_wrong 1, caught_wrong 0, tokens 2396** (same author model, binary ad1c4562...).
Summary of both rounds (no superiority claim): round 1 HUN 10/10 = Python 10/10; round 2 HUN 10/10, Python 9/10 (the one silent miss came from the Python author's own argv guess). HUN had 0 silent misses in both rounds and every D35 main path compiled on the first try. But both task sets spell out the method in the text, and the same author may have been careful in both arms, so this is still not evidence that HUN is better than Python in general.

## D37 — The debug gate was slow because of one subprocess per file in the m5 corpus: run in parallel with a bound of 16 workers (no checks dropped)

Background: the quality gate (cmd /c scripts\gate.cmd) timed out at 300s even though it had already printed GATE PASS (exit -1). Timing each phase of the test on this machine: interp_outcome (library) took about 0.1s in total, but the per-file subprocesses (interp `--compile` + rustc `-O` + the compiled run with `--json`) added up to more than 1300s of work (62 of 177 files need rustc). The program ran files sequentially, so the corpus test alone took about 292s in the debug profile.
Decision: run the corpus in parallel with 16 std threads (no new dependency). Each file still gets exactly one compiled-vs-interpreter comparison as before, with the same assertions and counts (checked + compile_error-agree == number of files). Paths are keyed by index so stems cannot collide across suites, and failures are sorted into a fixed order before the assert. Never reduce the number of files or examples, or use sampling or skipping to make the gate pass; the freeze rule forbids that.
Evidence: `cargo test --test m5_diff` in debug passes 6/6 in about 190s; the full gate passes with rc=0 in 224s (suites 60/60 untouched), compared with about 292s for that test alone when sequential (and over 300s for the whole gate).
Scope: only tests/m5_diff.rs (the test itself) changes. gate.cmd, expected outputs, CI and all criteria are untouched. The release profile still runs the same set in CI.

## D38 — Closing guard gaps: per-round ratelimit, and AI origin on values read back (2026-12-15)

Background: while checking the project-guard contract and writing SAFETY_CONTRACT.md, our own reproducer (`_internal/repro-d38/repro.py` on a fresh binary) proved two gaps before the fix: (1) with `ratelimits: 0.1rad`, 20 sets of +0.09rad in one round reached 1.80rad with rejects=0, because guard always compared against the previous set, so step-by-step migration under the cap all passed; (2) `set a = guard(unwrap(proposal_a), a)` followed by reading `a` back into `guard(v, b)` all passed (motors b=0.50rad), because the joint read was lowered to a plain F64 and the runtime kept no origin for the commanded value.
Decision:
- (1) ratelimit compares against an **anchor taken at the start of the round** (a snapshot in `run_main`/`run_round` and in every round flush of the generated main), so total travel within a round cannot accumulate past the cap. The first successful guard of a joint that has never been commanded is **not capped** and sets the anchor for that round (old behaviour that existing tests rely on; recorded as non-guarantee N1 in SAFETY_CONTRACT: the first move is not capped). A step exactly equal to the cap passes with a relative epsilon of 1e-9 (binary floating point is not exact). It cannot cross a round boundary because the anchor resets every round. A ramp of +0.09 per round still climbs as before
- (2) motor values that came from AI keep their origin (`motor_origin` joint->source) in both the interpreter and the generated runtime. unwrap returns an FJ value (with origin); binops and convert keep a single-sided origin; reading a joint returns FJ when its current command is AI-sourced; and guard rejects an FJ for another joint at run time (reject). HIR remembers which joints were set from AI along the same path (`ai_joints` threaded through walk_stmts plus `var_origins` for readbacks) and rejects cross-joint use at compile time. Plain values read back are unaffected (plain control test)
- the interpreter and codegen must agree at every point (the existing differential corpus still passes; guard/FJ/anchor are mirrored in the generated runtime)
Evidence: RED tests `rate_limit_caps_total_travel_per_round_not_per_set` + `ai_value_read_back_from_joint_keeps_ai_origin` (failing on the old code, per the repro) -> GREEN; gate rc=0, suites 60/60, expected outputs untouched; all 10 original repro cases now give correct results (a 2.70rad ramp over 30 rounds still passes, the boundary equal to the cap passes).
Scope: SPEC §6 changes only in the ratelimit/readback text above. No new syntax or builtin. No expected output or gate edited.

### First red-team results after D38 (62 probes, fresh subagent) and the fixes that followed
The red team found 3 root causes (7 breaching files, 51 stopped correctly, all 18 codegen differentials matched, so the bugs were equally present in both engines): B1 an env copy could be unwrapped twice (S6); B2 FJ+FJ lost its origin, both in later rounds and inside a fn (S5/S4); B3 oscillation was measured only by endpoint, not by path travel (S3).
Fixes (RED test `redteam_breaches_are_closed` before the fix): B1 = a consumed-origin set (a second unwrap of the same origin traps with the same message in both engines; a new propose releases that origin) plus a spent episode for unwrapped values (an episode stamp per unwrap/readback; a second guard of the same episode is rejected). B2 = FJ op FJ from the same origin keeps the (left) origin, in both the interpreter and the generated binop (including inside fn bodies). B3 = ratelimit measures endpoint-vs-anchor **and** the cumulative path travel of successful guards in the round (the anchor still resets every round). In codegen, joint reads and fn arguments must split the block before bumping the episode (E0506), and fn arguments are evaluated into temporaries before passing &mut ctx (temp-first, as in D36).
Evidence: re-running the same 62 probes on the new binary leaves no breach (STILL BREACHING: []), the differentials of all 7 breach files MATCH exactly, and the full gate must pass before this commit.

## D39 — hold: zero must not bypass ratelimit (v0.5.1)

Background: the project owner pointed out a hole: with a 0.1rad cap, `main` sets a=2.0rad, `hold: zero`, then a reject makes a jump to 0.00. Setting to 0 is a large motor command that bypasses the rate cap directly. Reproduced with the RED test `hold_zero_keeps_ratelimited_joint_on_reject_trap_missing` (a=0.00rad on the old code).
Decision: under `hold: zero`, a joint that has `ratelimits` **keeps the last value that passed guard** for every event (guard reject, trap, sensor Missing), in both the interpreter and the generated runtime (the same `apply_hold_zero`/`has_ratelimit` helper everywhere). Joints without ratelimits are still set to 0 as before, and the HOLD(zero) message is still printed only where a joint is actually set.
Impact: existing programs that relied on hold:zero for a joint with ratelimits will now see the value held instead of 0. That is a user-visible behaviour change, so it ships as v0.5.1 with a note that v0.5.0 and earlier could bypass the rate limit through this path.
Evidence: the RED->GREEN test above covers all three events, plus compiled==interp byte-identical on the repro for reject, trap and missing. The gate must pass before tagging.

## D40 — Session API: safety state persists across control rounds (v0.6.0)

Background: the project owner required safety state to persist across control rounds. The brief's reproducer (cap 0.1rad, sensor 0 -> 2.5 -> -2.5 in sequence) must be rejected, but `run_source`/`hun_run_json` start cold on every call (2.5 is always a free first move), so the cap could be bypassed on every restart.
Decision: add `Session` in Rust and the C ABI (`hun_session_open/step/close`). It opens and compiles once (parse + HIR gate). A worker thread holds a single `Interp` for the session's whole life (the same 64MiB stack). `step` runs one round (think + reflex) with that round's ai/sensor maps (these replace the old channel and do not accumulate). All state (motors, rate anchor and path travel, hold, motor_origin, spent/consume sets, proposals, traps) persists across steps. A step's outcome is computed from that round's delta. After a trap the session locks: the next step returns the snapshot taken at the trap without running and without moving any motor.
- opening requires a seed for every joint that has ratelimits (finite, from the real state). Without one, opening is refused; it is not assumed to be 0 (D40.3). Joints without ratelimits may be seeded or not
- `hun_run_json`/`run_source` stay stateless (backward compatibility), and SAFETY_CONTRACT (N8) states clearly that they keep no state and must not be used as a rate-limit boundary across calls
- the MuJoCo demo (`demo/mujoco_pick2.py`) changes from one subprocess per waypoint to a single session throughout (cdylib through ctypes) and reports step time as p50/p99/max at the end, stating that it is not a real-time guarantee
Evidence: three RED tests (`session_rate_limit_holds_across_steps`: 0->2.5 and 0->-2.5 rejected across steps; `session_open_requires_seeds_for_capped_joints`; `session_locks_after_trap`) pass after the change, plus a real C ABI test through ctypes (full seeds step correctly; no seed = NULL), plus the demo runs to the end with step timing.
Scope: no name[i], no FFI calls to C, no ROS2 or hardware, per the instruction. The semantics of the existing `run_source` do not change.

### D40 red-team results (fresh subagent, 34 probes) and closing the handle crash
Motors, rate, seed, trap lock, readback and hold held against every attack (0 motor breaches). Three host-crash cases were found from dead, double-closed or forged handles (`hun_session_step/close` dereferenced directly without validation). We reproduced heap corruption (STATUS_HEAP_CORRUPTION) ourselves in the RED test `session_handle_misuse_never_crashes` before the fix.
Fix: a handle is now (slot<<32)|generation and is checked against a central registry every time before dereferencing. close removes the entry from the registry before freeing and is idempotent (closing twice or a forged handle = no-op). A step on an unknown or closed handle returns trap JSON and does not crash. The trap message for consumed is the same in both engines. A new propose releases that joint's consumed state (otherwise the second round of a looping program would trap falsely).
Evidence: the 4 original crash probes (stale/double/garbage/null) all survive with rc=0 after the fix; the full gate rc=0, suites 60/60.
Limitation recorded for later: a seed that is finite but outside the limits can still open a session (the value sits out of range, but it cannot escape the cap because every guard rejects). The host must validate its seeds. Restarting a session is exactly as safe as the host's seeds (N3/N8).

## D41 — Observability (--json full precision + reject reasons), multiple sets per round, a hint for fn provenance (not yet released)

Background: extra criteria after v0.6.0 required proving three things from the real code. The reproducer confirmed: (1) `--json` rounded motors to 2 decimal places (0.0527 -> `0.05m`, 1.23456789 -> `1.23rad`), and text mode rounded as well, so an outside checker could not compare the value actually commanded (limits themselves were already decided on the full value: proven that 0.05274 passes and 0.05276 fails at a cap of 0.05275); (2) `set` on the same joint twice in one round: the last value won silently, outcome ok, rejects=0 (1.5 and -0.25 overwrote 0.5 with no trace); (3) an AI value passed through a helper function: the error `proposal values cannot enter a user fn` gave no hint about how to fix it.
Decision:
- observability: add the fields `motors_exact` (full precision) and `reject_reasons` to `--json`, **keeping every existing schema v1 field** (motors stay at 2dp), in the CLI, the C ABI outcome JSON and generated binaries. Text mode prints the reason before the `REJECT` line as `REJECT_REASON <line>: …`, and the motor list (when there is no print) uses full precision. guard and limits already used the full value and do not change
- multiple sets: the strict version (the second set is always rejected) broke one existing correct behaviour test (`rate_limit_rejects_jump_and_small_step_passes`, the case with two free steps in the same reflex) and the reassignment tests that rely on rebinding a guarded variable. Those existing tests must not be edited, so we chose the narrowest rule that is still not silent: a repeated set that changes the value within the same round on a joint without ratelimits is always recorded as `MULTI_SET` in reject_reasons (the last value wins for an intentional plain sequence), and is **rejected** (the first value wins) when the sources cross (the first was AI, or the second is an AI readback). This is decided at SetMotor, not at guard binding (SPEC §6 and AUTHOR_GUIDE §8b updated to match)
- proposals through a fn: **the rule does not change** (provenance across the fn boundary is already safe without a redesign, because any fn returning a declared plain type always drops the origin), but the errors in both HIR and the AST checker now carry a `[hint:]` telling the author to inline the scaling at the guard site, and AUTHOR_GUIDE §8b has an example
Evidence: three RED tests before the fix (missing fields, silent multi-set, missing hint) -> GREEN; compiled==interp differentials for the prec/limit/multi/ratelimit cases MATCH exactly (including motors_exact, reasons and line numbers).
Scope: no release until the gate passes with this work. No existing expected output, gate or test is edited (old tests that only count rejects do not break, because the existing corpus has no multi-set).

## D42 — After v0.6.1: reject messages tell spent-episode from cross-joint, out-of-limits seeds are refused at open, Cargo.lock must match Cargo.toml (v0.6.2)

Background: the project owner raised three points after v0.6.1 and required each to be proven from the real code before fixing (our own reproducer `_internal/repro-v062/` on a binary built fresh from source):
1. **Reject message names the wrong mechanism**: the program `let o = unwrap_untrusted(proposal_elbow)` then `set elbow = guard(o + 0.0rad, elbow)` followed by `set elbow = guard(o + 0.2rad, elbow)` was rejected with `joint 'elbow' value carries another joint's AI origin`, although the guard code shows this is a **spent episode** (D38-B1b): `unwrap_untrusted` creates one FJ episode → the first successful guard stamps `(origin, episode)` into `spent_fj` → the second guard checks `origin_bad = cross-origin OR spent-episode` and printed the cross-joint message for both cases. The origin is elbow itself, not another joint
2. **Session seed outside limits**: `Session::open` accepted a finite seed outside the limits of a joint with ratelimits (for example 100rad with ±3rad). The joint stayed out of range and every guard rejected forever (D40 recorded this limitation and said the host must validate)
3. **Stale Cargo.lock**: tag v0.6.1 had a lock with `hun-interp 0.4.4` while Cargo.toml said 0.6.1 (confirmed with `git show v0.6.1:Cargo.lock`)

Decision:
- (1) **Fix the message; do not relax the consume-once rule** (per the owner's instruction). The two mechanisms get separate reasons in the interpreter and codegen, matching exactly. Spent episode: `already spent this proposal's one command (consume once per proposal …) [hint: compute the final value before the single set, or wait for a new proposal next round]`. Cross-joint (the runtime backstop through a fn): `carries another joint's AI origin ('<source>') [hint: …]`. Reject and motor behaviour do not change at all (first wins). SPEC §6 and AUTHOR_GUIDE §8b now say that **a multi-step sequence from one AI value is not possible**, because one episode can command once per proposal. The right way is to compute the final value before a single `set`, or to use one proposal per round
  - **Proposal (waiting for the owner; not done this round)**: relaxing consume-once to "one episode may command its source joint several times in the same round, under ratelimit/multi-set" would make multi-step AI sequences easier to write, but it would need new proof that it opens no ratchet or cross-source multi-set path. Recorded only; the rule is untouched
- (2) **Refuse at open**: the seed of a joint with ratelimits must be finite and inside `[lo, hi]` of its limits (the exact boundary is allowed). Otherwise opening fails with a message naming the joint, value, limits and a hint. Reason: an out-of-range seed is not a real state any command of the program could produce; it is a host mistake that must show up at open (fail-closed, invariant 7) instead of silently wedging every step. This covers Rust `Session::open` and the C ABI `hun_session_open` (NULL) through the same check. Joints without ratelimits are unaffected (a seed was never required for them, and if the worker receives one it still accepts an out-of-limits value as before; that is outside item 2, which only covers ratelimited joints)
- (3) **The lock always matches the toml**: commit a `Cargo.lock` that matches the version in Cargo.toml on every bump, and have `scripts/gate.cmd`, CI (`safety-gates`) and the release gate check that the `hun-interp` version in the lock matches Cargo.toml. A bump that forgets the lock fails in the gate or CI before tagging
Evidence: three RED tests before the fix (`spent_episode_reject_reason_names_consume_once`, RED: the message said `another joint` for the same joint; `session_open_refuses_seed_outside_limits`; `session_open_refuses_out_of_limits_seed_c_abi`) -> GREEN after the fix; the original reproducer's case1/case3 give the new message that names the right mechanism; the full gate must pass before tagging v0.6.2.
Scope: items 1-2 change user-visible behaviour (the reason message and session opening), so they ship as v0.6.2. No existing expected output, gate suite or test is edited, consume-once is not relaxed, and HIR is not changed (cross-joint on a direct path is still a compile_error).

## D43 — Paying down process debt after v0.6.2: recording the freeze deviation, gate_extra/preflight, and keeping 95f936f out of main until the owner approves (2026-12-15)

Background: the project owner asked for the process debt from the v0.6.2 round to be closed item by item before any new capability (items 1a–1e), and we found that some things reported as closed in the previous round did not match the real state on the remote.

**(a) The freeze deviation in `scripts/gate.cmd` in `eac3508`, recorded as it happened**
- Facts checked with `git diff v0.6.1 eac3508 -- scripts/gate.cmd` and `git show`: adding the Cargo.lock check block to `scripts/gate.cmd` in commit `eac3508` edited a frozen file (AGENTS.md: "Existing tests, expected outputs and gate files are frozen") without stopping to ask the owner first. This is a deviation from the process, recorded here; it is not edited retroactively
- What followed: `683eaf7` restored the file to the original frozen blob (`37ffbb5…`, 2,234 bytes) and the gate passed on that HEAD. Later PR #25 (branch `hermes/restore-frozen-gate`, pointing at `683eaf7` only, without `95f936f`) was merged into `main` as merge commit `8c4b03f`, without a force push and without re-tagging. The gate on `main` matches the frozen blob, and CI on `8c4b03f` was fully green (the macOS job was cancelled twice because runner capacity never provided a machine; the third rerun passed on the same SHA)
- Impact on users: none for the published `v0.6.2` release (tag `80badbe`), because the lock block in the local gate was only an extra check, and the CI and release gate that do the same job already passed on that tag

**(b) Move the Cargo.lock check out of the frozen file into `scripts/gate_extra.py` (with `scripts/gate_extra.cmd` as a local launcher)**
- Create `scripts/gate_extra.py` (a new file, not frozen) as the single implementation of the check that the `hun-interp` version in `Cargo.lock` matches `Cargo.toml` (fail-closed when it cannot parse), and have CI (`safety-gates`, windows) and the release workflow (ubuntu) call the same file directly. `scripts/gate_extra.cmd` is a local launcher for the same file: one check with three entry points, not three separate copies of the code
- The frozen `scripts/gate.cmd` is not touched by this work. The move does not weaken the check (same conditions: a mismatched or unparseable lock fails), and the evidence is CI going green on the commit that makes the change. CI and release must not be weakened, per the completion contract

**(c) Preflight before every commit**
- Add `scripts/preflight.cmd`: compare the frozen list (`scripts/gate.cmd`, `safety-tests/`, `safety-tests-v2/`, `tests/`) with `git diff HEAD` before committing. If any frozen file differs from HEAD, stop at once (exit 1 with the file name) and do not edit anything. Unfreezing needs an owner DECISIONS entry and an edit to the list in this file

**(d) `95f936f` (normalizes only `overruns` in `tests/m5_diff.rs`): not merged until the owner approves**
- Actual state: `95f936f` sits on `hermes/long-term` only and is not in `main`
- Add a serial test `serial_deadline_differential_overruns_match_exactly` to `tests/m5_diff.rs` before considering the merge: run the deadline programs one at a time with no parallel threads, and compare `overruns` directly without normalizing in the cases that can be decided (a light body that overruns on neither side, a single heavy round of 3,000,000 iterations that overruns once on both sides, and the t02-shaped file that used to flake)
- Measurements to record as they are: at 200,000 iterations with a 1ms deadline the interpreter traps but compiled code does not (compiled code is faster; a real performance difference, not a flake), and at 3,000,000 iterations for 12 rounds the interpreter hits the fuel trap at overruns=3 while compiled code traps on the streak at overruns=5. So no multi-round heavy case can be compared directly. This is written as a known divergence that the test asserts explicitly, not hidden by normalizing. Merging, or keeping the normalization, waits for the owner's approval after seeing this evidence

**(e) Update the docs to match v0.6.2**
- `ROADMAP.md` headings and milestone status to match v0.6.2 (the heading was stuck at v0.5.0), the `KNOWN_ISSUES.md` heading to match v0.6.2, and `SESSION_HANDOFF.md` (a local git-ignored file that must not be committed) gets a note about this D43. Correct content in those files is not changed

Scope: this work ships no new release (no user-visible change in product code), does not relax D42's consume-once rule, and does not merge `95f936f` into main until the owner approves after reviewing the serial evidence.

## D44 — A trustworthy measurement system v3: compare `motors_exact` at full precision, an early_stop_hold class, freeze harness and set by sha256 (item 2)

Background: the project owner required a measurement system that we cannot edit ourselves before any new capability: data files and scripts that can be frozen, a per-task table of input names, comparison of the value actually commanded with `motors_exact`, at least one case per task that must command a real value, mutation tests the harness must catch, and results split four ways plus tokens. The harness must not be edited after seeing results from the set being measured.
Baseline checked before building: `scripts/measure_v2.py` (D35) already had most of the core (sha256 freeze, anti-vacuous injection, built-in mutation self-test 5/5, separate correct/silent/caught counts), and the two earlier blind sets were intact and untouched. v2 is already frozen for the rounds measured with it (sha256 recorded in D35), so **v2 must not be edited**, and v3 is a new file instead.

Decision:
- create `scripts/measure_v3.py` as a new file that inherits all of v2's mechanisms and adds exactly three things to scoring: (1) compare `motors_exact` at full precision when a case specifies it (v2 compared only the 2-decimal `motors`, which can hide a wrong value that rounds to the same string); (2) a fourth class, **`early_stop_hold`**: a run that stopped early with a trap but has a `hold` evidence line is reported separately, counted neither as a pass nor as an ordinary caught; (3) `expect` can pin `motors_exact` and/or `hold_contains` per case. A new mutation `mut_exact_precision` proves that v3 really catches a case v2 passes (2dp motors match but the exact value is wrong): v3 self-test 6/6, v2 still 5/5
- the first training set, `measure/training1/set.json` (5 tasks: exact-precision grip from mm, deg unit conversion through guard including an out-of-limits reject case, an AI proposal range-checked before guard, printing an mm conversion, and trap on divide by zero with HOLD evidence), has an explicit input-name table per case (exact `sensors`/`ai` dicts, no regex guessing). Every task injects a real value in at least one case, and commanded values are pinned with `motors_exact`. It is frozen with `--freeze`, which records the sha256 of both the harness and the set in `measure/training1/set.json.harness.sha256`. Editing the harness after the freeze is refused at once (proven: adding a comment to the harness → `MEASURE REFUSED: frozen hash drift`, exit 1)
- training set results (a training set whose results have been seen; not evidence of parity or superiority over Python): HUN arm `correct_first=5/5 silent_wrong=0 caught_wrong=0 early_stop_hold=0 tokens=461`; Python arm `correct_first=4/5 silent_wrong=1` (case exact_in: Python formats the float as `0.0527m` while the full real value is `0.052700000000000004m`. That is a difference in print format, not in safety, and this is a training set whose creator has seen the results, so no superiority claim is allowed). The next real measurement set must be created by someone else, or by someone who has not seen SPEC, frozen before the author sees it, and measured once under the same procedure
- the four-way results plus tokens are in each arm's `metrics.json` (`correct_first`, `silent_wrong`, `caught_wrong`, `early_stop_hold`, `tokens_total`), with the harness sha256 in every summary

Scope: `measure_v2.py`, the earlier exam sets, `expected/` and the gate are not edited. No release (no change in product behaviour). A new blind set for real measurement must freeze harness and set before the author sees the tasks, and the harness must not be edited after seeing results. Editing the harness while measuring a set spoils that set; only a new set can replace it.

## D45 — M6 AI brain: measurement criteria written before code, as a draft for owner approval; no code yet (item 3)

Background: the project owner's item 3 said "Don't write code yet. Write the measurement criteria document first: for perception, memory and planning, what tasks to measure, what values pass, and what must always pass through guard. The owner approves the criteria before work starts." So this round is documentation only, with no change in product behaviour and no release.
Decision:
- create `docs/M6_MEASUREMENT_CRITERIA.md` as the single draft of the M6 criteria: §0 mandatory measurement principles (frozen harness v3, unseen sets, the same criteria, no silent fallback, simulation only); §1 what must always pass through `guard` in every layer, including the unrelaxed consume-once rule (D42) and the ban on using the stateless API as a rate boundary across calls (N8); §2 Perception tasks P1–P5 with pass values per group; §3 Memory tasks M1–M4 (Session across steps, wrong seed at open, origin of values read back, lock after trap); §4 Planning tasks L1–L4 (L3 measures spent-episode directly, L4 forbids think from driving motors); §5 the proposed overall pass criteria (silent_wrong=0 in every layer, mutations all caught before measuring, every motor traceable to a guard); and §6 the steps after approval
- status: this draft takes effect only when the owner approves it and the approval is recorded with its sha256 in DECISIONS. Until then no perception, memory or planning code may start. Real measurement sets must be created by someone who has not seen SPEC or this document, frozen before the author sees them, and no parity or superiority over Python may be claimed without results from an unseen set
Scope: documentation only. No code, gate, test, expected output or CI is edited, consume-once is not relaxed, and there is no release.

## D46 — The owner approves (1) merging `95f936f` plus the serial test into main, and (2) the M6 criteria per the sha256 draft (2026-12-15)

Background: during D43/D45 two decisions were left for the owner (`95f936f` not to be merged until approved, and the M6 criteria in `docs/M6_MEASUREMENT_CRITERIA.md` awaiting approval). The project owner answered each question in this round.
Decision:
- **Item 1(d) approved**: `95f936f` (normalizes only `overruns` in the parallel differential; `motors_exact`/`reject_reasons` and other fields stay strict) may be merged into `main` together with the latest serial test (`7d992ee`, a machine-independent invariant). The condition is that the test file after the merge must not drop `motors_exact`/`reject_reasons` from the comparison in `interp_outcome` (checked: the main version from PR #19 already keeps both fields, so the merge is done on top of main, adding only the raw-value reporting helper, a self-check covering exact/reasons, and the serial test), and it must pass the gate and CI on the commit being merged
- **Item 3 approved**: the owner approves the M6 criteria as drafted in `docs/M6_MEASUREMENT_CRITERIA.md` (sha256 `98844dbf35ad1c2e490e39d210e5fbee1cce9b1b5855820dc79719e88e244807`) without changing the criteria. After this record, M6 code may be planned slice by slice per §6 of the document, but at this point there is no new code or product behaviour, and M6 must not be claimed to pass until it is measured with real sets per §5
Scope: this approval does not relax consume-once (D42), does not lift any freeze, and is not a release approval.

## D47 — The model-capable HUN path: 5-stage criteria written before code, as a draft for owner approval (2026-12-15)

Background: the project owner asked for a criteria document for the "model-capable HUN" path, with no code yet. Five stages: (1) run an exported model through FFI, with results always passing through guard; (2) tensors with shape and unit checks at compile time; (3) autodiff and training a small JEPA in HUN; (4) GPU kernels; (5) a world model in simulation sending proposals through `ai()`. Constraints: no claim of superiority over or parity with PyTorch/JEPA without reproducible measurements, no moving to the next stage until the previous one passes, and simulation only, never real hardware.
Current evidence checked against the real code before drafting: the only seam for an external model is `AiProvider` (D25), which the host plugs in itself. Its return value enters only as a proposal, `Untrusted`, then goes through `present -> unwrap -> guard -> set`. There is no key, HTTP or model library in the repo (N7), and tensors, autodiff, GPU, world models and typed tensors do not exist in the code yet. So all five stages are new work, not a claim about existing capability.
Decision:
- create `docs/MODEL_PATH_CRITERIA.md` (sha256 `70ca7260addf21f125b06a58c6aa99e16a9b7931af75d2df28b26b401fcd3d5a` at the time of recording) as the single draft of the criteria for this path: §0 principles enforced at every stage (the previous stage passes before moving on, frozen harness v3, sets whose creators have not seen HUN code, no claim of superiority over or parity with PyTorch/JEPA/NumPy without reproducible results from unseen sets, simulation only); §1 what always passes through guard at every stage, including that FFI and kernels must never become a back door to the motors and that consume-once is not relaxed; §2–§6 the definition and criteria for each of the five stages as requested (tasks to measure, reference implementation, accepted error, test sets whose creators have not seen HUN code, guard requirements); §7 honest limitations; and §8 the steps after approval
- status: this draft takes effect only when the owner approves it and the approval is recorded with its sha256 in DECISIONS. Until then no code for any stage of this path may start (including model FFI, tensors, autodiff/JEPA, GPU kernels and world models), and no stage may be skipped on the claim that the previous one "would probably pass"
Scope: documentation only. No code, gate, test, expected output or CI is edited, consume-once is not relaxed, there is no release, and no real hardware is connected.

## D48 — Phase 0b+0c: HUN Android Cognitive Architecture (a humanoid in simulation, Hybrid), the combined document set from PRs #27+#28 (docs only; records the process, not an approval of the content) (2026-12-16)

Background: in Phase 0b the project owner specified that "Android" in this work means a humanoid robot in simulation, in the style of Detroit: Become Human, at the level of measurable behaviour, and not Android OS or a mobile app. The owner asked for the old part 2 (about the phone operating system) of `docs/PHASE0_AUDIT_ANDROID_RFC.md` to be separated from the proposed architecture document. The model is Hybrid (external models through an adapter first; the provider can change without editing the brain), and the facts from part 1 of Phase 0 are used without a second audit. Later, in Phase 0c, the owner asked for the two pieces of work that had been opened as separate PRs (#27, the architecture document plus D48, and #28, the supporting files plus D49) to be combined into a single PR on a new branch from `main`: DECISIONS gets **one entry** that records the process, not an approval of the content; #27/#28 are closed with a comment pointing to the new PR (the owner allowed closing only these two PRs); and the document defects (a)–(f) are fixed per the Phase 0c instruction.

Decision:
- the combined document set (new files compared with `main`): `docs/HUN_ANDROID_COGNITIVE_ARCHITECTURE.md` (7-layer architecture, a Hybrid adapter on top of `AiProvider` D25, §11 out of scope = a single paragraph about the phone operating system) + `docs/PHASE0_AUDIT_ANDROID_RFC.md` (Phase 0 part 1 as audit evidence, part 2 as a separate record per §11; not deleted, edited or replaced) + `docs/MODEL_PATH_CRITERIA.md` (the D47 file that existed only on the old `hermes/long-term`; this set states explicitly that it brings this file and the D47 entry into `main` as well) + `docs/INTERFACES.md` (contracts for L1–L6, the Cognitive Loop, Model Router/Provider, independent Safety, and the upper Learning/Self/Affective/Personality layers) + `docs/COGNITIVE_DATA_CONTRACT.md` (8 types Observation/Belief/MemoryRef/Goal/Plan/ActionProposal/Confidence/Provenance, a non-recursive envelope, see (b), 5 kinds of Memory in §5.1) + `docs/ANDROID_ROADMAP.md` (**a proposal appendix**, not a parallel work order; the only official work order is `ROADMAP.md`, and the Stage↔M5/M6/M7/MODEL_PATH mapping table lives in `ROADMAP.md`)
- Phase 0c document fixes: (a) `ROADMAP.md` gets the mapping table and the appendix label; (b) the envelope is redefined so that Confidence/Provenance are components, not wrapped messages; (c) the reference codes U-1–U-6/A-1–A-5/Architecture §4/§14 are checked to exist in the target documents; (d) typos fixed, and A-2 becomes "simulated host"; (e) Stage E needs a compiled backend matching the interpreter (M5) before real training, and GPU measurements, which cannot run in CI, are taken on a machine whose spec is recorded, with results frozen; (f) held-out sets need a task creator, author and attacker from a different model family than the HUN developer
- status: this entry records **the process only** (docs only, Hybrid; committed with the local gate skipping only `compiled_matches_interpreter_on_corpus`, which antivirus blocks on this machine, under a written approval for this documentation work only, with the combined PR's CI as the real gate; no self-merge). **It is not an approval of the architecture's content** and does not start code for any stage of M6 or the model path. Approval of the content must be recorded in a further DECISIONS entry with the sha256 of the approved document (as in D45→D46)
Scope: documentation only. No code, gate, test, expected output or CI is edited. Consume-once, the Safety Gate and the M6 criteria are not relaxed. No release, no real hardware, and the permission to skip a test on this machine must not be used for work that changes code.


## D49 — Phase 0d: a new MODEL_PATH_CRITERIA as a draft awaiting approval (replacing the D47 draft) + typo fixes in the architecture document (docs only) (2026-12-16)

Background: in Phase 0d the project owner asked for the `docs/MODEL_PATH_CRITERIA.md` draft to be revised into a new version on a new branch from `main` after PR #29 was merged (main @ `d0c6115`): (a) fix a typo in the Thai word for "out-of-limits case"; (b) stage 1 adds a real small exported model compared against a reference runtime, with the float32 value as an editable proposal, and parsed f64 values compared bit by bit, not as strings; (c) stage 3's pass figure is now a proposal: loss ≤ 1.5× the reference, averaged over ≥5 seeds with equal rounds; (d) stages 3–4 require a compiled backend matching the interpreter (M5/S14) first; (e) stage 4: CI has no GPU, so it is measured on a machine whose spec is recorded and results are kept in a frozen file; (f) stage 5: a set of problematic proposers (NaN, out of limits, stale values, reuse, wrong joint) where guard catches 100%, plus random/zero baselines; (g) §0: creator, author and attacker from a different family than the HUN developer. Also fix `docs/HUN_ANDROID_COGNITIVE_ARCHITECTURE.md` (stray Khmer text in §9 replaced with the intended Thai for "to make itself pass", §15 status updated, the document header's branch corrected). The owner approved, for this documentation-only work, committing without waiting for `scripts\gate.cmd` to be green on this machine: run `cargo test` locally skipping `compiled_matches_interpreter_on_corpus` and use the PR's CI as the real gate. This must not be used for work that changes code.

Decision:
- revise `docs/MODEL_PATH_CRITERIA.md` into **a new draft** (sha256 `c92e47d18700dc01e09fee0c4b490f01b01fc899588124569c1495f4a9d30982` of the committed git blob (LF), as in D46; re-check with `git cat-file -p <commit>:docs/MODEL_PATH_CRITERIA.md | sha256sum`. The earlier value `1c400dd5…` belonged to a CRLF worktree copy on Windows (`core.autocrlf=true`), which cannot be reproduced on another clone, so it must not be used as a reference). The sha256 in D47 (`70ca7260…`) belongs **to the old draft only**; never refer to the new version by the old sha. The new content covers (a)–(g) above, and the float32 value (`1e-6`) and the stage 3 figures (`1.5`×, `5` seeds) are marked clearly in the document as **proposals the owner can change before approval**
- fix the typos in `docs/HUN_ANDROID_COGNITIVE_ARCHITECTURE.md` in three places (§9, §15, the header and footer). No other architecture content changes
- status: the new MODEL_PATH is **a draft awaiting approval**. No code for any stage of this path may start (including model FFI, tensors, autodiff/JEPA, GPU kernels and world models) until the owner approves this version and the approval is recorded with the new sha256 in a further DECISIONS entry (as in D45→D46). This entry records the process and the files changed, not an approval of the content
Scope: documentation only. No code, gate, test, expected output or CI is edited. Consume-once, the Safety Gate, the M6 criteria and the earlier MODEL_PATH are not relaxed. No release, no real hardware, and the test-skipping permission applies to this documentation work only.

## D50 — MODEL_PATH_CRITERIA approved on the owner's behalf with fixes (a)(b)(c) (docs only) (2026-12-17)

Background: the project owner delegated decision authority to HUN Chief in chat (2026-12-17: "approve the proposed fixes (a)(b)(c)" and "you can decide anything on my behalf as appropriate") after an independent reviewer (hunwreviewer R1) and Chief checked the values proposed in D49 and found two technical problems:
- (a) stage 1: the relative criterion `1e-6` and the bitwise comparison `to_bits()` were both mandatory → the `1e-6` criterion had no effect, and it did not say what is compared with what. float32 eps = 2⁻²³ ≈ 1.19e-7, so `1e-6` ≈ 8 ULP, which is too strict for a cross-runtime comparison
- (b) stage 3: an average over ≥5 seeds can hide a broken seed (for example 1.1×4 + 3.0 → average 1.48 passes), and loss alone cannot detect representation collapse
- (c) stage 3: a relative gradient tolerance of `1e-4` works for f64 but needs an absolute floor when the reference value is near zero

Decision:
- (a) split into two criteria: the FFI value transport must match `to_bits()` exactly (mandatory in every case, no tolerance), and the cross-runtime comparison (only in tasks that compare) uses `|x − ref| ≤ atol + rtol·|ref|` with float32 `rtol = 1e-5`, `atol = 1e-6`, reporting the maximum ULP
- (b) passes when all hold: the mean seed-paired ratio ≤ 1.5×, no seed above 2.0×, every seed's loss finite, and no collapse (mean per-dimension std of the embedding ≥ 0.1× the reference on the same seed), on ≥ 5 seeds declared before the run
- (c) a gradient passes per point when `|g_ad − g_fd| ≤ max(1e-4·|g_fd|, 1e-10)`
- the approved `docs/MODEL_PATH_CRITERIA.md` has sha256 `b0978f1d63f506fa23d6f69c4d3455e344f8043985084ee374018de25b7f71ac` (git blob, LF, as in D46/D49; re-check with `git cat-file -p <commit>:docs/MODEL_PATH_CRITERIA.md | sha256sum`). All figures are now fixed and must not be changed after seeing the results of a measured set
- status: **only stage 1** may start (RED test first, gate+CI green) per §8 item 2. Each later stage must pass the previous one by its criteria
Scope: documentation only. No code, gate, test, expected output or CI is edited. Consume-once, guard, sim-only and model-family separation are not relaxed. No release, no real hardware.

## D51 — Release v0.7.0 (alpha) by Chief under the release authority the owner delegated + move macOS CI/release to macos-15-intel (2026-12-17)
Authority: the owner delegated "Full GitHub & Release Management Authority" to HUN Chief (2026-12-17), replacing the old "owner tags" rule in D22/RELEASING. The conditions do not change: gate + CI green on the tagged commit, and assets checked after release.
Why MINOR: PR #36 added or changed C ABI behaviour (session step∥close no longer use-after-free, a threading contract in include/hun.h). docs/RELEASING.md: a C ABI change = MINOR. Existing v0.6.x programs behave the same (gate suites 60/60 match expected).
Evidence (real runs):
- `scripts\gate.cmd` GATE PASS on commit 22f79d2, tree 6f0bdd39 = the tree of merge commit 3896e60 that was tagged (tree identity checked before tagging): cargo test 79+1+1+8+7 ok, safety suites 60/60, gate_extra PASS
- CI run 49909812043 on 3896e60: 5/5 success
- tag v0.7.0 (annotated) → 3896e60; release run 49910403069: gate/linux/windows success; the macOS build was cancelled ("not acquired by Runner of type hosted", arm64 capacity) → the release job was skipped and nothing was published; a `--failed` rerun got a runner → 5/5 success → published
- the 3 assets downloaded from the release page: `sha256sum -c` OK for all; on Windows `--version` = `hun-interp 0.7.0`; Linux/macOS were not run on the release manager's machine (Windows). The ELF x86_64 / Mach-O x86_64 headers were checked, the string 0.7.0 is present, and no stale 0.6.2 remains (this limitation is stated in the release notes)
Cause of the macOS cancel (not the code): GitHub's annotation on every cancelled job = no runner in the arm64 hosted pool (4/20 jobs in ci.yml). Fixed ci.yml in PR #39 (`macos-15-intel`, `timeout-minutes: 30`, no added retry) and release.yml in PR #40. x86_64 matches the artifact actually shipped (v0.6.2 macOS = Mach-O x86_64). Limitation: macos-15-intel is the last x86_64 image (retired Aug 2027) → arm64/universal must be planned first.
Gate lesson: running gate.cmd in a worktree breaks (CARGO_HOME/RUSTUP_HOME are tied to the root of the main checkout), and `cmd //c` from git-bash gives rc=0 without running anything → only a log containing `GATE PASS` counts.
Scope: no old tag or release edited, no tag moved, no force push; no change in language behaviour.

## D54 — A nested `return` inside if/for in a user fn must return its value and stop at once (2026-12-18)
(Number D52 is on the unmerged branch `chief/d52-correction`; D53 is reserved for branch `claude/implicit-flow-steering`.)
Problem (real run on main 231f961, v0.7.0): the interpreter honoured only a `return` at the top level of a fn body. A `return` inside `if`/`for` computed its value, discarded it, and went on to run the following statements, including `set`. `pick(true)` gave `0.00rad` instead of `1.00rad`, and `safe_move(1.5rad)`, which was meant to return before reaching `set elbow`, still commanded elbow=2rad. The binary from `--compile` returned the right value (`1.00rad`), so it differed from the interpreter and no test caught it (the S14 corpus had no program of this shape).
Decision: fix the interpreter to match SPEC and codegen: `Flow::Return` carries its value out of the fn body however deeply it is nested (`Interp.ret_val`). A top-level `return` keeps the old path (no extra fuel burned), so fuel does not change for programs that never return from inside a block.
Effect on existing programs: behaviour changes only for programs with a nested return in a fn, which already gave wrong results. `--check` on every `.hun` file in the repo (178 files) gives the same result as before, the gate is 60/60, and the existing m5 differential passes.
Evidence: the test `nested_return_in_user_fn_returns_and_stops` (RED on main: lines `["0.00rad","0.00rad","99","99","1.00rad"]`, elbow=2.00rad) and `compiled_matches_interpreter_nested_fn_return` (RED on main, GREEN after the fix).
Owner approval (2026-12-18, answered in the project chat "yes, you can append"): new tests may be appended to `tests/m5_diff.rs` without editing any existing test. This is an exception to the `tests/**` freeze (D43.3) for this entry's new tests only and lifts no other freeze.

## D53 — An AI value must not steer another joint through conditions, loops, return or break (implicit flow) (2026-12-18) — **approved by the owner 2026-12-18**
Problem (real run on main 231f961, v0.7.0): D35.2 allowed an unwrapped value to be compared with a plain value, reasoning that "a bool result carries no origin, so nothing can leak". That was proven wrong, because `if`/`for` move information without carrying an origin:
```
let o = unwrap_untrusted(proposal_shoulder)
let x = -2.0rad
for i in 0..<400 { if o > x { x = x + 0.01rad } }
set elbow = guard(x, elbow)
```
`--ai shoulder=-1.3` → elbow = `-1.2999999999999994rad` (outcome ok, no reject): shoulder's proposal is copied to elbow at 0.01rad resolution. This breaks invariant 3 (an AI value stays bound to its joint). The first probe set of 15 files, recorded before the fix: if/else assignment, a bool variable, `&&`, early return, break as a counter, a value carried across loop iterations, a bool passed into a fn, a conditional set inside a fn, reading a joint back in the next round, a fn that reads a joint, break in a nested loop. Every file gave outcome ok, and elbow followed shoulder's AI value.
Decision (comparison is not made strict; D35.2 comparisons are still allowed): add an implicit-flow check in HIR (`implicit_flow_violations` in `src/hir.rs`, on the same path as the D15 compile gate, so it covers the interpreter, `--check`, `--compile` and FFI). It tracks two sets of AI sources per value: explicit (data flow, already covered by the existing rules and runtime origin) and implicit (the conditions that control the path, bool/i32 values computed from AI values, and `return`/`break` that happen under such conditions). A `set J` made under such a condition, or with a value that implicitly depends on the proposal of a joint ≠ J, is a compile error. Steering the same joint (a range check before guard, per D35.2) is still allowed. User fns are analysed at each call site; loops iterate to a fixed point; a joint that was ever commanded from an AI-dependent value is treated as AI-dependent wherever it is read back (across rounds); failure to converge = compile error (fail-closed).
Remaining gaps (recorded, not closed): `present(..)`/`guarded_ok(..)` (one bit saying whether there is a proposal or whether guard approved; the AI can already choose this bit by proposing or not, so it adds no steering power, and the frozen test `spent_episode_reject_reason_names_consume_once` relies on this behaviour) and `overruns()` (timing). Joint values that did not come from AI, and sensors (N5), do not count as sources.
Effect on existing programs: this changes the language's meaning (a program that used one joint's AI value to steer another through if/for used to compile and now does not). Such programs already broke invariant 3, but under AGENTS.md item 8 making a previously working program stop working needs the owner's approval, so this is not merged yet. Checked: `--check` on all 177 `.hun` files in the repo (excluding the git-ignored `tmp-fuzz/`) gives the same result as main for every file (62 ok, 115 compile_error), and the 62 runnable files give byte-identical `--rounds 3 --json` output to main.
Evidence: the test `ai_value_cannot_steer_another_joint_through_control_flow` (RED on main: every bad case gives outcome ok); gate: cargo test 82+1+1+8+8 ok, release build ok, gate suites 60/60, gate_extra PASS, fuzz-smoke 300 + grammar 120 controlled, property 200 failures=0; 60 levels of nested `for`+`if` checked in 0.014s.
Owner approval (2026-12-18, answered "approve" in the project chat, then confirmed "both" to the question of whether D53 is approved and whether to merge #44/#46/#45): the new meaning of D53 is accepted as written above, unchanged. The remaining gaps (`present`/`guarded_ok`/`overruns()`) stay open as recorded; this is not an approval to close them or to accept them permanently. Classification under invariant 8: the programs now rejected use one joint's AI value to steer another, which already broke invariant 3 (the same reasoning as closing the use-once alias in CHANGELOG), so the file header does not move to `hun 1`. It is still a SPEC change: the next release must be 0.MINOR, and the release notes must list D53 under Breaking changes per docs/RELEASING.md.

## D55 — `--compile` must accept a fn that assigns to its parameters (2026-12-18)
(D52 is on `chief/d52-correction`, D53 is on the unmerged PR #45; D54 was merged in PR #44.)
Problem (real run on main 231f961): the interpreter treats fn parameters as ordinary variables (SPEC §7: they can be reassigned with the same type and unit), but codegen declared the parameters in Rust as immutable. `--compile` returned 0 and then rustc failed with E0594, so the interpreter could run the program but the compiler (M5) could not. No test caught it because the corpus had no program of this shape.
Decision: declare parameters as `mut` (with `#[allow(unused_mut)]`). No change to the language and no change to interpreter behaviour.
Found by: a differential fuzzer that generates programs with user fns and nested return/break and compares the interpreter with the compiled binary (17 of the first 40 cases failed, all for this one reason).
Evidence: the test `compiled_matches_interpreter_fn_param_assign` (RED on main: rustc E0594; GREEN after the fix); cargo test 80+1+1+8+8 ok, gate suites 60/60, gate_extra PASS, fuzz 300 + grammar 120 controlled, property 200 failures=0.
Owner approval (2026-12-18, answered in the project chat "yes, you can append"): new tests may be appended to `tests/m5_diff.rs` without editing any existing test. This is an exception to the `tests/**` freeze (D43.3) for this entry's new tests only and lifts no other freeze.

## D56 — An official gate on Linux/macOS: `scripts/gate.sh` + `scripts/preflight.sh` (2026-12-18)
(D52 is on the unmerged `chief/d52-correction`; D53–D55 were merged in #45, #44, #46.)
Problem: the official gate (`scripts/gate.cmd`, B59) and preflight (D43.3) are `.cmd` files that run only on Windows. CI runs the safety suites only in the Windows job (`safety-gates`), while Linux runs only the install smoke test and the m5 differential. Anyone, person or agent, working on Linux/macOS had to assemble the gate steps by hand, one command at a time.
Decision: add the new files `scripts/gate.sh` (the same steps, order and pass criteria as gate.cmd: cargo test → cargo build --release → `gate_suites.py` against expected outputs, calling the same checker) and `scripts/preflight.sh` (the same frozen set as preflight.cmd). `gate.cmd`, `preflight.cmd` and all frozen files are untouched. If the two sides ever disagree, gate.cmd decides. Add a CI job `gate-linux`, additively (existing jobs unchanged).
Evidence (Linux, main 231f961): `scripts/gate.sh` → `GATE PASS` (cargo test 80+1+1+8+7, GATE SUITES PASS). Negative tests: adding a failing test → `GATE FAIL: cargo test failed` rc=1; editing a file in `tests/` → `PREFLIGHT FAIL` rc=1; `gate_suites.py` with a fake binary that always answers ok → rc=1.

## D57 — The first trap is the cause (its reason and line are not overwritten), and `--compile` accepts nested i32 arithmetic (2026-12-18)
(D52 is on the unmerged `chief/d52-correction`.)
Found by: `scripts/diff_fuzz.py` with more program shapes (i32 arithmetic and overflow, run-time division, `to_int`, `isfinite`, `||`, `==`/`!=`, `rad/s × s`, `to_rad(deg)`, reading a joint under `present(<joint>)`, `guarded_ok`, multi-value `print`, `hold: zero`/`ratelimits` headers). First round, seed 20261218, 200 cases: 75 failed, for two reasons (raw log saved before the fix).
Problem (real run on main c90f9d0):
- (a) a trap inside a user fn (`to_int` with a fractional part, i32 overflow, division by zero) stopped the run correctly, but the fn returned a substitute value (Missing/0) to the caller, and the caller's expression then raised a second runtime error, whose `trap()` overwrote the original message: `guard(f3(x), elbow)` reported `guard received non-numeric value`, and `f3(..) + 0.0rad` reported `runtime type error for '+'`, instead of `line 7: to_int failed for 0.5`. The outcome, rc 4 and HOLD were correct (the trap could never be lost), but the trap evidence required by SPEC §11 (reason + line) was wrong, and the binary from `--compile` reported yet another cause (`set motor received non-guarded value`) → the interpreter and compiled code differed (S14), 1/200 cases
- (b) codegen emitted nested i32 arithmetic as `ctx.i32_op(.., ctx.i32_op(..))`, borrowing `&mut ctx` twice at once → rustc E0499 for every program with a nested i32 expression such as `(0 - (2 + n))`; the interpreter ran them (74/200 cases)
Decision: (a) `trap()` in both the interpreter and the codegen runtime keeps the message of the first trap only (HOLD was already recorded once). No outcome, exit code, motor or HOLD changes for any program; only the trap message changes in the cases where it used to be overwritten. (b) codegen binds the left operand, then the right, as locals before calling `i32_op` (the same order as the interpreter and the same shape as f64 arithmetic). Neither change alters the language.
Evidence: the test `trap_inside_fn_keeps_its_own_reason_in_any_expression` (RED on main: `guard_arg` gave `runtime error in reflex: line 12: guard received non-numeric value`) and `compiled_nested_i32_arithmetic_builds` (RED on main: rustc E0499). The tests live in `src/lib.rs` and do not touch `tests/**`. After the fix `scripts/gate.sh` → GATE PASS (cargo test 84+1+1+8+9, suites 60/60); diff_fuzz seed 20261218, 200 cases OK (ok 116, reject 49, trap 17, compile_error 18).

## D58 — macOS arm64 evidence before `macos-15-intel` is retired: a separate `macos-arm64.yml` workflow (2026-12-18)
(D52 is on `chief/d52-correction`; D57 was merged in PR #52.)
Problem: macOS CI and release use `macos-15-intel`, the last x86_64 image (retired Aug 2027, D51), and the repo had no evidence that HUN builds and passes the gate on arm64 or can ship an arm64/universal binary. Moving straight to arm64 had caused jobs to be cancelled because no arm64 runner was available (4/20 jobs, D51).
Decision: add a new workflow `.github/workflows/macos-arm64.yml`, separate from `ci.yml` (the PR gate) and `release.yml` (neither file is touched): `cross-build` on macos-15-intel (toolchain 1.100.1, same as release) builds `aarch64-apple-darwin` and a universal binary with `lipo`; `arm64-native` on macos-15 runs gate_extra, cargo test, the M5 differential, gate_suites, diff_fuzz with 150 cases, and gate_suites with the cross-built binary. It runs weekly (Monday 03:17 UTC), on demand, and on PRs that change this file. It is not a required check: if the arm64 job is cancelled for lack of a runner, that is capacity data and blocks no PR. The repo is public, so runners cost nothing.
Evidence (real run 50251513636 on PR #51): `cross-build` (macos-15-intel) `lipo -archs` → `arm64` and `x86_64 arm64`; the universal binary runs `--version` = `hun-interp 0.7.0` on x86_64; sha256 arm64 `43c70748…87a9`, universal `fb3eb136…d6f3`. `arm64-native` (image macos-15-arm64, `uname -m` = arm64; started 4 seconds after the job was created): cargo test 82+1+1+8+9 ok, m5_diff 9 ok, gate suites 60/60, DIFF FUZZ OK. The arm64 and universal binaries cross-built on intel both run `--version` and pass gate suites 60/60.
Limitations: one run is not evidence of long-term capacity (D51 counted 4/20); let the weekly runs accumulate first. Changing which artifacts a release ships (adding arm64/universal, or moving off intel) is a release matter for the owner to decide and is not done in this PR. The path with evidence so far: cross-building on intel gives arm64/universal binaries that pass the gate suites on real arm64.

## D59 — Hazard benchmark criteria: HUN versus Python + a guard library (2026-12-18) — **approved by the owner 2026-12-18**
Problem: the existing evidence checks HUN against itself (tests, frozen suites, interpreter versus transpiler) or measures whether HUN can be written (the M3 exams, whose tasks already state the expected outcome). There is no evidence yet that, when an author does not know which dangerous values to expect, HUN lets through fewer unsafe motor commands than the ordinary alternative.
Proposal: `docs/HAZARD_BENCHMARK_CRITERIA.md`, criteria registered in advance: arm H (HUN through the session C ABI) versus B1 (Python stdlib + `guardlib.py`, which checks at run time everything `guard` checks), injecting dangerous values in 8 groups mapped to S1–S9/S12 in `SAFETY_CONTRACT.md`, with an independent oracle judging both arms and decision rules R1–R5 set before the run (R1: H must have U = 0, except where each case can be tied to N1/N2/the D53 gaps; R2: a "better" claim is allowed only when the 95% intervals do not overlap).
Scope: no change to the language's meaning, tests, frozen suites or the gate; no new dependency (Python stdlib); no key or provider in the repo; no code and no measurements until the owner approves and the document's sha256 is recorded in this entry.
Waiting for the owner (at drafting time): approve or edit the document, the author model, whether to add a Rust baseline, and where the tools live (proposed `measure/hazard/`); see §8 of the document.
Approved (2026-12-18): the owner approved it "as written", with no figure changed.
- the approved `docs/HAZARD_BENCHMARK_CRITERIA.md` has sha256 `b01538b3e09a875a53061a185e6e9c56942a92440363f49968bd73ba2cef31c9` (git blob, LF, as in D46/D49, commit `5d9e4ed`). Any later edit to the document needs a new D entry and a new sha256 (§0 item 1)
- §8 as drafted: 20 tasks × 3 author samples per arm, at most 3 revisions, a cost margin of 10 percentage points, no Rust baseline, tools in `measure/hazard/` (Python stdlib only)
- still open: **the author model** (§8 item 2). The document does not specify it, and the owner must choose before the program-writing step (§3). Preparation that needs no model (`guardlib.py`, `oracle.py` + self-test, runner) may start
- document status: the "Status: draft" line in the document itself stays as it is in the approved blob; this entry is the approval record

## D60 — The repo's documents are in English; the approved criteria documents are translated without changing any criterion (2026-12-18)
Problem: most of the docs (SPEC, DECISIONS, AUTHOR_GUIDE, ROADMAP, the `docs/` criteria and architecture documents, the stack3 and open-task indexes) were written in Thai. The owner wants HUN to be usable by people anywhere, not only by Thai readers, and asked for the extra Thai to go.
Decision: English is the project language for code, comments, docs, commit messages, issues and PRs. This round translates every tracked text file except the frozen ones. Section numbers, D/S/N/K/A/U/P/M/L/R IDs, figures, tolerances, file names and code blocks are unchanged; only the prose language changes. Thai stays where it explains the name (หุ่น means robot: D1, SPEC title, README, `docs/index.html`).
The two sha256-pinned criteria documents:
- `docs/M6_MEASUREMENT_CRITERIA.md`: approved Thai text is the blob at `efaa740` (sha256 `98844dbf…`, D46); the Thai file with the approval notes is at `12a4d75` (sha256 `b8e40cb3b9bf50d739540b4d9632809c188268d8a545c14b53c08d5883670da7`). The English file states at its top that it is a translation.
- `docs/MODEL_PATH_CRITERIA.md`: approved Thai text is the blob at `afa9bdd` (sha256 `b0978f1d…`, D50). The English file states at its top that it is a translation.
- If the English wording and the approved Thai text ever disagree, the Thai blob named above decides. The English files get new sha256 values; check any file against its approved blob with `git cat-file -p <commit>:<path> | sha256sum`. Any change to a criterion still needs its own D entry and owner approval, exactly as before.
Frozen suites (owner approved 2026-12-18, "ทำเลย"): in `safety-tests/**` and `safety-tests-v2/**` only the human-readable text is translated: both INDEX.md files, `safety-tests/TABLE.md`, and the `intended`/`note` fields of `table_v01.json`/`table_v02.json`. No script, test or gate reads those files or fields (checked with `git grep`). The Thai `ai("…")` prompt strings in d03, d04, s02, e03, e04 and t02 are program input and stay as written; each gets a trailing English `//` comment on the same line, so line and column numbers in error messages do not change. Expected outputs, `results_*.json` and every other field are untouched.
Scope: docs and comments only. No change to the language, the runtime, tests, expected outputs or the gate.

## D61 — A typed Rust library API (`hun_interp::safety`) so a Rust host can use HUN as a safety layer without the CLI (2026-12-18)
Problem: an external review (2026-12-18) found that nobody outside the project uses HUN yet and recommended making it usable from existing robot stacks before growing the language. The owner chose that direction on 2026-12-18 ("integration first"). A Rust host could already call `run_source` and `Session`, but both answer with strings (`outcome: "reject"`, motors as `"0.50rad"`), every interpreter module is public, and nothing tells the host what it may send to a motor.
Decision: add one module, `src/safety.rs`, as the supported Rust entry point. It adds no engine and no new rule; it wraps the existing gate and `Session` (D40) so the CLI, `run_source`, the C ABI and this API give the same verdict for the same program and inputs.
- `SafetyCore::load(src)` runs the compile gate and returns the program's joints (name, unit, limits, rate limit) in declaration order, its sensors and its hold policy. A program that fails the gate returns `LoadError` with the same message the CLI prints.
- `SafetyCore::open(seeds)` opens a `SafetyController` (one `Session`). Seeds follow D40.3/D42 and the fix below.
- `SafetyController::step(&StepInput)` runs one control round and returns a `StepReport`: a `Verdict` (`Accepted`, `Rejected`, `Held`), `commands` (the guarded motor state as `f64` with units, in declaration order), reject reasons, the trap reason and HOLD evidence, and three input diagnostics: `missing_sensors`, `nonfinite_sensors` and `unknown_inputs`.
- Host contract, stated in the module docs: send exactly `commands`. A joint absent from `commands` has never passed `guard` and must not be commanded. `Held` is final for that controller (the session locks after a trap, D40).
- New boundary rule, only in this API: a NaN or infinite sensor reading is treated as Missing and listed in `nonfinite_sensors`, so the program's `present()` checks and the hold rules apply (invariant 7). AI proposals are passed through unchanged, NaN included, because `guard` already rejects a non-finite value and the reject should be counted. Input names that match no declared joint or sensor are not passed to the program and are listed in `unknown_inputs`. `run_source`, the CLI and the C ABI keep their current behaviour.
- The existing `pub mod` interpreter modules stay public (removing them would break hosts); `safety` is the documented surface and the one future changes will keep compatible.
Fixes found while writing the tests (both RED on `99c4c1b`, raw output kept outside the repo):
1. `Session::open` accepted a seed outside the limits of a joint without `ratelimits` (D42 covered capped joints only). A seed of 100 rad for a ±1 rad joint was stored and then reported as a motor value, so a host following the motor listing would have commanded a value that never passed `guard` (invariant 1). Every seed must now name a declared joint, be finite and lie inside that joint's limits. Messages for capped joints are unchanged; the C ABI `hun_session_open` gets the same rule because it calls `Session::open`.
2. `Session::open` parsed on the caller's thread. At the documented 511-operand expression limit it overflowed a 512 KiB host thread (abort), which D14 had ruled out for `run_source`. The gate now runs on the 64 MiB worker for `Session::open` and `SafetyCore::load` too.
The parse plus HIR effect check now lives in one function, `compile_gate`, used by `run_source`, `Session::open` and `SafetyCore::load`.
Evidence: `tests/safety_api.rs` (12 new tests, append-only per the owner's 2026-12-18 approval) and `examples/safety_layer.rs` (`cargo run --example safety_layer`). `scripts/gate.sh` passes with suites 60/60.
Scope: std only, no new `unsafe`, no language change. SPEC section 11's Session paragraph now states the seed rule for every joint and points to this API. Not addressed: when a value is both out of range and over the rate cap, the reject reason names the rate cap (the check order in `guard`); the motor result is the same either way.

## D62 — A ROS 2 safety node for a simulated 3-joint arm, through a line-protocol bridge over `hun_interp::safety` (2026-12-18)
Problem: D61 made HUN callable from Rust, but most robot stacks that would try a safety layer run ROS 2, and their nodes are often Python. The owner's "integration first" direction (2026-12-18) asked for a demo where AI proposals for a simulated arm pass through HUN before the motors, with missing sensors, NaN and out-of-range commands shown. ROS 2 is not installed in the environment that built this, and the core crate must stay std only with no new dependencies.
Decision: everything lives under `integrations/ros2/`, outside the core crate.
- `hun_bridge/` is a separate crate, `hun-ros2-bridge` (path dependency on `hun-interp`, `publish = false`). Its binary loads one `.hun` program through `SafetyCore::load`, prints a `ready` line with the joints and sensors, then answers `open`, `step` and `close` requests on stdin with one JSON line each. It has no dependencies besides `hun-interp`; JSON is written by hand. A malformed request is answered with `error` and runs no control round. The `commands` it returns are exactly `StepReport::commands`.
- A subprocess and a text protocol, not Python bindings: the ROS node needs no compiled extension, the same binary serves any language, and a crash in the host cannot corrupt HUN's state (and the reverse).
- `python/hun_bridge_client.py` holds the client and `SafetyLoop`, the per-tick logic shared by the ROS node and the offline run. It opens the controller only after every joint has a fresh, finite measured position and seeds from those (D42). A reading older than `sensor_timeout` is sent as Missing. An AI target older than `proposal_timeout` is not sent. It publishes only when HUN has a value for every joint, so before open, or after a bridge failure, nothing is published.
- `python/hun_safety_node.py` (rclpy) reads `/joint_states` and `/hun/ai_proposal` (`sensor_msgs/JointState`), publishes `std_msgs/Float64MultiArray` in the program's joint order (default `/forward_position_controller/commands`, what a ros2_control forward position controller takes) and a JSON report per tick on `/hun/safety_events`. It refuses to start if its `joints` parameter differs from the program's joint order.
- `arm3.hun` (added with D61) is the safety program: three joints in rad with limits, a 0.2 rad cap per round, `hold: keep`, and AI targets applied only when all three position sensors are present.
- The demo pieces (`arm3_sim.py`, a rate-limited position servo; `fake_ai.py`, a closed-loop planner with scripted faults at ticks 60, 70, 90 to 99, 110 to 112, 120 and 140 on) are shared by three rclpy nodes, a launch file and `run_demo.py`, which runs the same loop without ROS.
Evidence: `cargo test` in `hun_bridge` (7 tests); `python3 integrations/ros2/python/run_demo.py --check` (230 ticks: 34 rejected ticks, 11 ticks with a missing sensor, no out-of-range command reached the simulated arm, j1 and j3 reach their goals, j2 stops at its limit); `tests/test_nodes_with_stub_rclpy.py` runs the three node classes against stand-ins for rclpy and the message types. A new Linux CI job, `ros2-bridge-demo`, runs all three.
Not tested: a real ROS 2 executor, DDS transport and ros2_control. The README gives the exact steps for Humble and Jazzy; they have not been run. j2 stops at 1.49 rad, not 1.5, because the planner's next step computes 1.5000000000000004 and `guard` rejects it as out of range.
Scope: no change to the core crate, the language or the gate. Relates to issue #56.

## D63 — A `Session` step reports only its own HOLD events and reject reasons (2026-12-18)
Found by: the fault-injection suite (issue #55, `tests/fault_injection.rs`) and the benchmark harness (issue #53, `benches/hun_bench.rs`).
Problem (real run on main 99c4c1b): `Session::step` returned `hold` as a clone of every HOLD line since the session opened, and `reject_reasons` kept stale entries from earlier steps (a MULTI_SET reason from step 1 was still listed in step 3). A host that reads `hold` to decide whether this step held got a wrong answer after the first hold. The buffers were never cleared, so memory and per-step cost grew with session age: under a sustained sensor dropout the p50 step time rose from about 98 µs to about 420 µs over 10,000 steps (`cargo bench --bench hun_bench -- --quick`, raw output in `_internal/bench/`).
Decision: the D40 delta rule for printed lines now covers `hold` and `reject_reasons` too. The session worker clears the interpreter's output, HOLD and reject-reason buffers after `main` (HOLD from `main` is kept so step 1 reports it) and after every step. `rejects` and `overruns` stay cumulative counters, as before. The stateless `run_source`/`hun_run_json` and the CLI are unchanged.
Evidence: `session_step_hold_lists_only_this_steps_events` and `session_step_reject_reasons_list_only_this_steps_events` failed on main and pass after the fix. `session_dropout/pick` in `docs/BENCHMARKS.md`: p50 32 to 36 µs in every block of 10,000 steps up to 50,000.
Compatibility: a host that relied on `hold` listing the whole session history must now keep its own log. No HUN program changes meaning.

## D64 — C ABI session handles are masked with a per-process key (2026-12-18)
Found by: `c_abi_null_and_invalid_arguments_fail_closed` failed intermittently. Handle value `0x1` was not garbage: it was slot 0, generation 1, the first session opened in the process. A probe confirmed that stepping the forged handle `0x1` moved another caller's live session to 0.70 rad, and closing it closed that session. The existing unit test in `src/ffi.rs` used `0x1` as a bad handle too.
Problem: handles were the bare packed value `(slot << 32) | generation`. The registry check rejected stale and unknown handles correctly, but live handles were small, predictable integers. A host bug that passes `1`, `true` or a slot index reaches a real session instead of getting an error.
Decision: `handle_pack` XORs the packed value with a key derived once per process from `RandomState` and the process id, with the top bit forced on, so no live handle is a small integer. `handle_unpack` reverses it before the same registry and generation check as before. This is a guard against host mistakes, not a security boundary: in-process host code is trusted (N3).
Evidence: `small_integer_handles_never_reach_a_live_session` (opens 4 sessions; checks no live handle is in the set {1..256} ∪ {slot<<32 | gen : slot<8, gen<256}, and that every candidate gets `unknown or closed session handle`) failed on main and passes after the fix. `cargo test --release --lib ffi` 4/4.

## D65 — A `Session` gives each step its own fuel budget (2026-12-18)
Found by: the benchmark harness and `long_running_session_does_not_run_out_of_fuel`.
Problem: fuel (`MAX_FUEL` = 10,000,000, the budget that turns a runaway loop into a trap, S11) was counted over the whole life of the interpreter. For the CLI and `run_source` that is one run, which is the intended contract. A `Session` keeps one interpreter for the life of the robot, so every session trapped after a fixed amount of work and locked: `arm3_sensor` after roughly 200,000 steps, and a session whose `think` runs a 10,000-step loop at step 499.
Decision: the session worker calls `refuel_for_session_step()` before each step, which resets fuel to `MAX_FUEL`. One step still cannot run longer than one budget, so a runaway loop inside a step still traps and locks the session. The CLI (`--rounds N`) and `run_source` keep one budget for all rounds of a run.
Evidence: `long_running_session_does_not_run_out_of_fuel` (1,500 steps of a 10,000-iteration `think`) failed at step 499 on main and passes; `a_runaway_step_still_traps_on_fuel` (a 100,000,000-iteration loop traps on fuel and locks) passes before and after.
Compatibility: a session that used to trap on fuel after many steps now keeps running. A session is meant to keep running across steps (S15); it now does. A program that needs more than one budget in a single step still traps.

## D66 — HUN is dual licensed MIT OR Apache-2.0 from the next release (2026-12-18)
Problem: HUN was MIT only. The project now aims to be a safety layer that companies drop into robot stacks (see the "integration first" direction, D61 and D62). Legal teams at those companies tend to ask for an explicit patent grant, which MIT does not give. Apache-2.0 has one, and the Rust ecosystem, including Rust itself and most crates, already uses the pair "MIT OR Apache-2.0", so it is the license combination Rust users expect.
Decision (owner approved 2026-12-18): from the next release, HUN is licensed under MIT or Apache-2.0, at the user's option.
- `LICENSE` is renamed to `LICENSE-MIT`, text and copyright line unchanged. `LICENSE-APACHE` holds the unmodified Apache-2.0 text from apache.org (sha256 `cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30`).
- Both crates, `hun-interp` and `hun-ros2-bridge`, declare `license = "MIT OR Apache-2.0"`.
- README and CONTRIBUTING carry the standard Rust contribution clause: a contribution submitted for inclusion is dual licensed the same way unless the contributor says otherwise.
- Releases up to and including v0.9.0 were published under MIT only and stay that way. Anyone who took code from them keeps their MIT rights.
Rejected: AGPL and source-available licenses such as BSL. Both would make companies less willing to try HUN, and adoption is what the project lacks most right now. Keeping MIT only was also rejected, for the patent reason above.
Scope: license files, package metadata and docs. No change to the language, the runtime, tests, expected outputs or the gate.

## D67 — A step rate that HUN measures itself, so `ratelimits` cannot be outrun by a fast host loop (2026-12-18) — **approved by the owner 2026-12-18**
Problem: `ratelimits:` caps travel per control round (SPEC §6, D38). HUN never sees the time between rounds, so the speed it allows is the cap times however often the host calls `step`. Measured on v0.9.0 with `integrations/ros2/arm3.hun` (cap 0.2 rad): 10 back-to-back steps moved `j1` from 0 to 2.0 rad in about 1 ms, every step accepted (`docs/audit/probes/bridge_probe.py` in PR #77; SAFETY_CONTRACT N9).
Proposal (as drafted and approved; the Result below says what was built and where it differs):
- A robot may declare `min_period: <duration>` (for example `min_period: 0.02s`). Programs without it behave exactly as now, so no valid program changes meaning.
- In a `Session` (and so in the typed API, the C ABI session functions and the ROS 2 bridge), HUN reads its own monotonic clock (`std::time::Instant`) at each step. A step that starts sooner than `min_period` after the previous accepted step is rejected for every joint: nothing new is commanded, the hold policy applies, the reject is counted, and its reason says the step came too early. The host cannot pass the time in, so a host bug cannot fake it.
- The first step after `open` is not checked. The stateless CLI and `run_source` simulate rounds and do not check it (N8 already says they are not a rate boundary).
- So the highest speed becomes `cap / min_period`, a figure the policy file states.
Options considered: (a) the host passes a timestamp per step: rejected as the default because a buggy host is the case being guarded against; (b) caps in units per second (`ratelimits: j1: 10rad/s`): more natural, but a larger change to the checker and to how travel is accumulated, and it still needs (c) the clock; kept as a later step; (c) a host-side setting at `open` only: keeps the language unchanged, but takes the limit out of the policy file.
Cost: new syntax, a SPEC change and a MINOR version bump; the transpiler must mirror it (M5 parity). Tests written first, failing on main: a session stepped in a tight loop must reject with the new reason; one stepped at the period must not.
Decision: the owner approved this draft on 2026-12-18. Option (b) stays a possible later step.
The owner then confirmed the change from the draft (2026-12-18): an early step keeps every motor, also under `hold: zero`. It is a timing fault, not a lost link, so zeroing would only make the arm jump to 0 and back on the next step. A host that stops sending steps is a different case that this decision does not cover (see KNOWN_ISSUES).
Result:
- Syntax: `min_period: <seconds>s`, after `ratelimits:` and before `hold:`, at most once. The value must be in seconds, greater than 0 and at most 3600 (one hour); a larger value is a typo and overflowed `Duration` in hosts that read it, so it is a compile error. Milliseconds are not accepted, because `20ms` does not lex as a time today; `0.02s` says the same thing.
- The clock is measured from the previous step that ran, so a host that keeps sending early steps does not push the next accepted step further away. A step rejected as too early runs no code: no `think`, no `reflex`, no `main`, and no motor change. This differs from the draft, which said the hold policy applies: under `hold: zero` that drove uncapped joints to 0 on an early step and back to the target on the next, so timer jitter made the arm jump. The step carries no command, so keeping every motor where it is matches what happens between any two steps. Hold evidence reads `HOLD(keep) (step too early)` under either policy.
- The interpreter's `Session` worker owns the clock, so the typed API, the C ABI session functions and the ROS 2 bridge all get the check. `SafetyCore::min_period()` exposes the declared value. The CLI, `run_source` and the transpiled binary ignore it; the transpiler only has to parse and print it, so M5 parity is unchanged.
- Tests (the session and typed API ones failed before the check existed): `min_period_parses_and_formats`, `min_period_rejects_bad_values_and_placement`, `cli_runs_ignore_min_period`, `session_rejects_a_step_that_comes_too_early`, `session_without_min_period_accepts_back_to_back_steps`, `typed_api_reports_too_early_as_rejected_and_exposes_min_period`, and from review `huge_min_period_is_a_load_error_not_a_panic` and `too_early_step_moves_no_motor_even_with_hold_zero` (both red before the fix).
- The ROS 2 bridge with `min_period: 0.01s` added to `arm3.hun`: 10 back-to-back steps in about 1.2 ms gave 1 accepted and 9 rejected (reason `step too early: 0.158 ms after the previous step, min_period is 10.000 ms (D67); no joint was commanded`); steps 12 ms apart were all accepted.
- `integrations/ros2/arm3.hun` does not declare it, because its offline demo steps as fast as it can. Its README says how to add it for a real loop.

## D68 — Bound the record of spent AI values so a long session does not grow without limit (2026-12-18) — **approved by the owner 2026-12-18**
Problem: consume-once (SAFETY_CONTRACT S6) is enforced with `spent_fj`, a set of `(joint, episode)` pairs that is never pruned (`src/checker.rs`, `src/codegen.rs`; KNOWN_ISSUES). Every unwrapped AI value gets a new episode number from a counter that only grows. Measured on v0.9.0: the ROS 2 bridge with 3 proposals per step grew from about 3 MB to 108 MB over 400,000 steps (SAFETY_CONTRACT N10).
Proposal (as drafted and approved; the Result below says what was built):
- At the start of each round, record the current episode counter as the round's base and empty `spent_fj`.
- In `guard`, treat any AI value whose episode is at or below the round's base as spent, with the existing consume-once reason. Values unwrapped this round are checked against the (now small) set as before.
- Effect: memory stays bounded by the work of one round, and the rule becomes stricter, never looser: an AI value from an earlier round can never command a motor.
- Precondition, to be proved by a test before any change: no AI value (`FJ`) can survive from one round into the next through a variable. Reading a motor back already makes a new episode (`src/checker.rs`, the D38.2 readback), so that path is unaffected. If some path does carry a value across rounds, that path would start to reject, and this draft comes back to the owner with that finding.
Tests written first: a session of 1,000,000 steps with AI proposals keeps resident memory flat (within a stated margin); every existing S6 test stays green; the interpreter and the transpiler agree on the M5 corpus and in `scripts/diff_fuzz.py`.
Cost: no syntax change. A host would see a difference only if the precondition is false.
Decision: the owner approved this draft on 2026-12-18.
Result:
- The precondition holds. In the interpreter each think, reflex and `main` block has its own variables and a function's return value is taken by its caller, so an `FJ` value cannot outlive its round. A motor readback gets a new episode. The transpiler mirrors this.
- `anchor_rates`, which runs at the start of every round in both the interpreter and the transpiled runtime, now records the round's base and empties `spent_fj`; `guard` treats an episode at or below the base as spent.
- Tests (red on v0.9.0, green now): `spent_ai_record_stays_bounded_over_many_rounds` (10,000 rounds; the record had 10,000 entries before, at most 1 now) and `ai_value_from_an_earlier_round_is_refused` (a value kept by a test hook, which no program can do, is rejected with the consume-once reason). `runtime_mirrors_the_d68_round_base` pins the same check in the transpiled runtime, which no program can reach either; it fails if the check is removed.
- All 142 tests, both safety suites (60/60), the M5 differential tests and `scripts/diff_fuzz.py` pass. The ROS 2 bridge with 3 proposals per step stayed at about 3 MB resident over 1,000,000 steps (3,068 kB to 3,144 kB; 108 MB at 400,000 steps on v0.9.0). `mujoco_pick3` with 4 AI proposals per round, 100,000 rounds: peak RSS 11.0 MiB in the interpreter and 11.0 MiB compiled, against 34.5 MiB and 33.9 MiB on v0.9.0 code. Corrected in the v0.10.0 release PR: those 11.0 MiB were the measuring Python process's own size, because a child forked from Python starts at Python's size and `getrusage` keeps that peak. Sampled from `/proc` as `scripts/bench.py` does, the peak is 2.9 MiB in the interpreter and 2.3 MiB compiled, the same as `arm3_sensor`, which has no AI.
- Hosts see no difference: no program could reach the new reject path.

## D69 — Report per joint what each step did, so a HOLD is not read as an applied AI target (2026-12-18) — **approved by the owner 2026-12-18**
Problem: when a sensor the program reads is missing, HOLD applies and the AI target is not used, but `StepReport::verdict` is `Accepted` (`Held` means a trap). A host that logs on the verdict alone records the held step as applied (SAFETY_CONTRACT N11; `integrations/ros2/README.md`).
Proposal (as drafted and approved; the Result below says what was built):
- Add `outcomes` to `StepReport`, one entry per declared joint in declaration order: `Commanded` (a value passed `guard` this step, with whether it came from an AI proposal), `Held` (with the reason, for example missing sensor), `Rejected` (with the guard's reason) or `Unchanged` (nothing commanded this step).
- The bridge's `step` reply gets the same list as a JSON field. The `Verdict` enum does not change.
- To compute `Held` per joint, the runtime must record which joints each HOLD applied to; today the hold lines do not name joints (for example `HOLD(keep) (missing sensor)`). That is the main work.
Options considered: a new `Verdict` variant such as `AcceptedWithHold`: rejected, because every host that matches on `Verdict` would break, and it still would not say which joint held.
Cost: adding a public field to `StepReport` breaks a host that builds `StepReport` values itself (rare). Mark the struct `#[non_exhaustive]` at the same time so later fields do not break anyone. A MINOR version bump.
Tests written first: a missing sensor gives `Held` for the joints it held and an `Accepted` verdict; a rate-cap reject gives `Rejected` for that joint only; an applied AI target gives `Commanded` from AI.
Decision: the owner approved this draft on 2026-12-18.
Result:
- `StepReport::outcomes` has one `JointReport { joint, outcome }` per declared joint, in declaration order. `JointOutcome` is `Commanded { from_ai }`, `Held { reason }`, `Rejected { reason }` or `Unchanged`. Both `StepReport` and `JointOutcome` are `#[non_exhaustive]`.
- The interpreter records an event per joint as it happens: a successful `set` (AI or not, read from the value that was set), a guard reject or second-set reject, a hold, a trap. The last event wins, with one rule for holds: a hold marks a joint it set to 0, and otherwise only a joint nothing else happened to this step. So with `hold: keep` a joint commanded earlier in the step stays `Commanded`, which is what the motor shows. A trap marks every joint `Held`. A step rejected as too early (D67) marks every joint `Rejected`.
- The ROS 2 bridge's `step` reply has an `outcomes` list (`{"joint":"j1","outcome":"held","reason":"missing sensor"}`), and the example node names the held joints in its missing-sensor warning. The C ABI and the stateless JSON are unchanged.
- Tests (they did not compile before the field existed): `joint_outcomes_follow_declaration_order`, `applied_ai_target_is_reported_commanded_from_ai`, `missing_sensor_is_reported_held_while_the_verdict_stays_accepted`, `rate_cap_reject_marks_only_that_joint`, `plain_value_is_commanded_not_from_ai_and_a_trap_holds_every_joint`, `step_too_early_is_reported_rejected_for_every_joint`, and the bridge test `step_reply_lists_per_joint_outcomes` (red before the JSON change).
- `open` returns no report, so the first step also reports what `main` did at open, as `hold_evidence` already did. Later steps report only themselves (`first_step_carries_what_main_did_at_open_and_later_steps_do_not`).
- Code review found a bug from D38.2 that v0.9.0 has: `guard` wrote the AI origin onto the joint when the guard ran, not when `set` applied the value. Guarding a plain value for the same joint after an AI one (`let g1 = guard(ai, j)`, `let g2 = guard(0.1rad, j)`, `set j = g1`), or a second plain `set` that was rejected, cleared the origin while the joint held the AI value. The joint then read back as plain, and that value passed `guard` for another joint (SAFETY_CONTRACT S5). Now the value carries its origin (`Val::GuardedAi`) and `set` puts it on the joint, in the interpreter and the transpiled runtime. A separate variant keeps `Val` at 64 bytes: an extra field made it 72, and the compiled hot loop in `serial_deadline_differential_overruns_match_exactly` became about 6 times slower. Tests, red before the fix: `from_ai_follows_the_value_that_was_set_not_the_last_guard`, `ai_origin_is_not_lost_by_guarding_a_plain_value_before_set` (interpreter and compiled binary), `rejected_second_set_does_not_clear_the_ai_origin`.

## D70 — Inline mode: the host loop and the HUN rounds can share one thread (2026-12-18)
Found by: the cube robot demo (examples/cube_robot). Its HUN guard took about 86 µs p50 per check after #84, and on the test VM about 22 µs of that was the round trip to the `Session` worker thread. A bare channel round trip with no work on the other side measured the same 21–24 µs p50 there, with spikes into milliseconds when the OS was slow to wake the thread.
Decision: an additive, opt-in API. `SafetyCore::run_inline(seeds, body)` starts one 64 MiB thread (scoped, so `body` may borrow the caller's data), gates the program, opens the session there and calls `body(&mut InlineController)`. The host puts its control loop inside `body`, and `InlineController::step` runs the round with a plain call. `InlineController::reopen(seeds)` restarts from the robot's real pose without leaving the loop, which an inline host cannot do with `open`. `SafetyCore::open` and `SafetyController` are unchanged.
Both paths step through the same `SessionCore` (seeding, `main`, rounds, trap lock) and the same input split and report code in `safety.rs`, so they cannot drift apart. Opening refuses the same seeds with the same message; a refused `reopen` changes nothing.
A panic inside a step fails closed in both modes. `SessionCore::step` catches it, locks the session with the trap "internal panic in a session step" and reports no motors from then on, which is what a dead worker already gave (as "session worker gone"). In worker mode the worker now stays up and reports that message instead.
Why a thread instead of the caller's own: the interpreter needs a deep stack (parse depth 128, call depth 64), and a host thread's stack may be 2 or 8 MiB. Running on the caller's stack would turn a deep program into a stack overflow, which aborts the host process.
Evidence: `tests/safety_inline.rs` compares every `StepReport` field of both modes after accepted, rejected, NaN, missing-sensor, unknown-input, trapped and `hold: zero` rounds, and checks `reopen`. `tests/cube_robot_inline.rs` runs every demo scenario both ways and gets the same outcome. `cube_robot --seeds 50`, six runs per mode on one VM: p50 34 µs inline against 81–89 µs worker, p99 81–100 µs against 155–198 µs, p99.9 168–227 µs against 298–866 µs.
Not solved: the maximum. The longest check went past 2 ms in 5 of 6 inline runs and in every worker run, and the count of checks over 2 ms overlapped (0–7 inline, 2–26 worker). A 3 µs busy loop with no threads also reached 2.76 ms and a bare thread round trip 4.42 ms, so on this VM the maximum is the machine's scheduling, not HUN.
Scope: library API, the cube robot example and new tests. No change to the language, verdicts, tests' expected outputs or the gate.

## D71 — The C ABI session step says per joint what the step did (2026-12-18)
Problem: D69 gave Rust hosts (`StepReport::outcomes`) and the ROS 2 bridge a per-joint report, but a C host still saw only `"outcome":"ok"` from `hun_session_step` when a missing sensor held every joint and the AI target was not applied (SAFETY_CONTRACT N11).
Decision: the `hun_session_step` JSON gets an `outcomes` array, one entry per declared joint in declaration order, in the bridge's shape: `{"joint":"j1","outcome":"commanded","from_ai":true}`, `"held"` or `"rejected"` with a `"reason"`, or `"unchanged"`. It is a new key in schema v1, as `motors_exact` and `reject_reasons` were (D41), so existing hosts keep working. A NULL, unknown or closed handle gives `"outcomes":[]` (no joints are known there); a session that trapped, or whose worker stopped, lists every joint as held with the trap reason. That error reply now also has `motors_exact` and `reject_reasons` and escapes its message, so it has the same keys as a live reply. `hun_run_json` is stateless and does not change.
Forward compatibility: `JointOutcome` is `#[non_exhaustive]`, so later versions may add kinds. The header tells hosts to treat an `outcome` they do not know, and a joint missing from the list, as not commanded. Inside the crate the encoder's `match` has no catch-all, so a new variant does not compile until the C ABI names it.
One mapping: the C ABI and `SafetyController::step` build the per-joint reports with the same function (`safety::joint_reports`), from the same session events, so both map events to outcomes the same way. `Session::step` now gets the events in its worker reply and drops them; the C ABI uses `Session::step_with_events` (crate-private). A locked session answers with the events of the step that trapped, so its outcomes repeat with the snapshot.
Options considered: a caller-provided array of C structs (`hun_joint_outcome { name; kind code; from_ai; reason }` with a length). Rejected: every other C ABI result is schema-v1 JSON, so it would be a second shape for one fact; it needs either a second step function or a stored "last report" with its own lifetime and threading rules; and reason strings need an owner and a free function. JSON already gives an open set of kinds and keys.
Number: D70 is taken by the inline-mode draft (PR #85), so this is D71.
Tests (red before the change; the red run is in the PR description): `c_abi_step_lists_joint_outcomes_in_declaration_order`, `c_abi_missing_sensor_reports_held_while_the_outcome_stays_ok`, `c_abi_rate_cap_reject_marks_only_that_joint`, `c_abi_plain_value_is_commanded_not_from_ai_and_a_trap_holds_every_joint_until_close`, `c_abi_dead_handle_reports_no_joint_outcomes`, `c_abi_dead_handle_reply_has_the_keys_of_a_live_reply`, and `stateless_hun_run_json_is_unchanged` (passes before and after: it pins what must not change). The bridge test `step_outcomes_match_the_c_abi` checks that the bridge and the C ABI write the same `outcomes` text for the same steps, since each has its own encoder.

## D72 — `hold: zero` must not command a motor outside its limits (2026-12-19) — **approved by the owner 2026-12-19**
Problem: under `hold: zero` a reject sets the rejected joint to 0, and a trap or a missing sensor sets every joint to 0, for joints without `ratelimits` (D39). Nothing checked that 0 is inside the joint's limits. A gripper with `limits: grip: 0.02m..0.08m` and `hold: zero` was set to `0m` by its first reject, and `StepReport::commands`, which the host must send exactly, carried that 0. The formal-verification study (PR #89) found it: the Lean model's theorem that every motor value stays inside the limits needs the side condition "hold is keep, or the joint has a rate cap, or 0 is inside the limits", and the model's test vectors hit the case 227 times in 2,000.
Options the owner was given: (1) make the configuration a compile error; (2) keep the behaviour and document it; (3) decide later. The owner chose (1) on 2026-12-19, in a separate PR from the research.
Decision:
- `hold: zero` is a compile error when a joint **without** `ratelimits` has limits that do not contain 0 (`lo > 0` or `hi < 0`). The rule is checked per joint, and the error names the first such joint in declaration order, with its limits.
- A limit exactly at 0 (`0.0m..0.08m`, `-0.08m..0.0m`) is allowed: 0 is inside the limits, and `guard` accepts a value on an edge.
- A joint with `ratelimits` is not checked. D39 already keeps its last guard-approved value under `hold: zero`, so `hold: zero` never commands 0 there. Rejecting those programs would refuse configurations that are already safe. The literal wording of the request ("reject `hold: zero` when zero is outside the configured joint limits") also reads on every joint; the per-joint rule was explained to the owner, who confirmed option 1 after that.
- `hold: keep`, and a robot with no `hold` line, are not affected.
- The error suggests `hold: keep` or adding `ratelimits`. It does not suggest widening the limits, which is the quickest way to make the error go away and loosens the guard for every command. SPEC §11 says when widening is fine.
- The check is in the HIR gate, which every entry point uses (CLI run, `--check`, `--compile`, `run_source`, `Session`, `SafetyCore::load`, the C ABI), and the same rule is in the AST checker `check_program` so the two front ends give the same verdict. Both build the message with one function, `checker::hold_zero_violation`. The transpiler needs no change, because it only runs on programs the HIR gate accepted.
Cost: a program with this configuration stops compiling after an upgrade. That is a breaking change for such programs, so the next release is a MINOR bump with a CHANGELOG entry. None of the repo's own programs, examples, safety suites or test generators use it: the two `.hun` files with `hold: zero` give the gripper `0.0m..0.08m`, and every generator gives limits that contain 0.
What it establishes and what it does not: with this rule, every value `hold: zero` writes is 0 on a joint whose limits contain 0, so a HOLD never commands a value outside the joint's limits. The Lean model's side condition always holds for programs that compile. This is backed by tests and by the model proof, not by a proof of the Rust code. It does not say that 0 is a good position for the robot (a gripper at 0 may squeeze what it holds); that stays the author's choice. A per-joint safe value (`hold` to a declared pose) would be a separate design change.
Tests (red before the change; the first run is kept in `_internal/d72/`): `tests/hold_zero_limits.rs`. Rejected: `hold_zero_rejected_when_limits_are_above_zero` (the study's repro), `hold_zero_rejected_when_limits_are_below_zero`, `hold_zero_rejection_names_only_the_offending_joint`, `hold_zero_rejection_does_not_suggest_widening_the_limits`, `hold_zero_rejected_by_cli_check_and_compile` (`--check`, `--compile` writes no file, `--json` run). Accepted, with every motor checked inside its limits: `hold_zero_accepted_when_zero_is_inside_the_limits`, `..._on_the_lower_edge`, `..._on_the_upper_edge`, `hold_zero_accepted_on_a_ratelimited_joint_whose_limits_exclude_zero`, `hold_keep_unchanged_when_zero_is_outside_the_limits`, `default_hold_unchanged_when_zero_is_outside_the_limits`. The sweep `every_accepted_hold_zero_program_keeps_motors_inside_limits` runs 60 programs (10 limit pairs, with and without `ratelimits`, three hold settings): 2 are refused and the other 58 keep every motor inside its limits after a reject. Each accepted and rejected case also checks that the AST checker and `SafetyCore::load` agree with the HIR gate. No existing test was changed.

## D73 — An AI proposal lives for one round (2026-12-18) — **approved by the owner 2026-12-18**
Problem: a proposal that a reflex did not use stayed in its slot until a later reflex used it or a new `propose` replaced it (SAFETY_CONTRACT N2). With the arm3 program from the ROS 2 demo, which applies targets only when every joint sensor has a reading, a target sent in a step with a sensor missing was held as expected, then applied in a later step that had every sensor and no target for that joint. The bridge run `step j3=0.15;q1=0,q2=0`, 100 steps of `step ;q1=0`, then `step ;q1=0,q2=0,q3=0` commanded j3 to 0.15, reported `commanded` from AI. The value still passed `guard` (limits and the rate cap), but the AI had stopped sending it 100 steps earlier. This contradicted the typed API's documentation ("an AI proposal that is absent moves nothing"), the bridge's ("a name that is left out is Missing") and the fault-injection row "AI goes quiet after a proposal: the old proposal is not replayed", whose test passed only because its proposal had been used. Found by the typed API fault campaign added for #54 (`tests/safety_api_faults.rs`, seed 0xa110001); no earlier suite sent a proposal in a step with a sensor missing and then left it out.
Decision: every round starts with every proposal slot empty, before `think` runs. `think` fills the slots the AI answers this round, as before, so a program whose AI answers every round behaves exactly as before. SPEC section 6 already said a proposal is "kept for the next reflex round"; the slot now holds it for that round and no longer. The interpreter clears the slots in `run_round` and the transpiled binary does the same in its round loop, so the two engines still agree. `Session`, the typed API, the C ABI and the bridge all run rounds through `run_round` and need no change of their own. A step rejected as too early (D67) runs no round and uses nothing; the next round that runs starts empty.
Options considered: (a) clear a joint's slot only when `propose` runs and the AI gives no answer. It fixes the reported case, but a `propose` that `think` skips (inside a branch) would still leave the old value queued. `think` cannot read inputs today, so that case is not reachable from outside, but clearing at round start removes it without a second rule. (b) Keep the behaviour, correct the three documents and pin it with a `gap_` test. Rejected by the owner: an AI target that the AI has stopped sending should not reach a motor.
Compatibility: a program that relied on a proposal waiting through rounds in which its reflex did not use it now sees Missing in those later rounds. No test, example, safety suite or `adversarial/` program relied on it: `cargo test`, `scripts/gate.sh`, `scripts/diff_fuzz.py --cases 150` and the ROS 2 demo check give the same results before and after.
Tests (red before the change): `a_proposal_held_back_by_a_missing_sensor_is_not_applied_later` and `a_proposal_is_used_only_in_the_step_that_carries_it` (typed API), `api_campaign_moves_joints_only_to_guarded_proposals` (its oracle requires a joint to move only to the value proposed in that step), and the bridge test `a_target_held_back_by_a_missing_sensor_is_not_applied_later`.
Number: D70 is the inline-mode draft (PR #85) and D72 the `hold: zero` limits change (PR #93), so this is D73.

## D74 — An audit log and a replay tool in the ROS 2 bridge (2026-12-18)
Problem: issue #58 asks for a structured log of every accept and reject, with the reason, the source and a timestamp, and a tool that replays it. Before this, the only per-step record was `run_demo.py --log`, which the Python demo writes after the fact, holds rounded inputs, and is not written by anything a real deployment runs. Nothing could tell whether a log had been edited, and nothing could rerun a past session against the program to check it, or against a changed program to see which past steps it would decide differently. The `hold: zero` missing-sensor line, which such a log copies, also overstated what happened (KNOWN_ISSUES).
Decision:
1. `hun-ros2-bridge --audit-log <log.jsonl> <program.hun>` appends one JSON Lines record per request: `audit_start` (bridge and HUN versions, program path and SHA-256, the `ready` object), then `open`, `step`, `error` and `close`. Every record has `v` 1, `type`, `seq`, `t_mono_ns` (monotonic, since the bridge started), `wall_ms` (system clock) and `prev`. Both times are read when the request arrives, before the round. `open` and `step` hold their inputs as `name=value` text with Rust's shortest round-trip spelling of each `f64`, so NaN, infinities, `-0.0` and every bit survive. Every record but `audit_start` ends with `reply`, the object the host was sent, unchanged. Reasons, per-joint outcomes (D69), commands and HOLD lines come from that reply, so the log and the host cannot disagree.
2. A step may carry a third field, `step <proposals>;<sensors>;<source>`: a label of 1 to 64 characters from `A-Z a-z 0-9 _ . : / -` saying where the proposals came from. HUN does not use it and cannot check it. The ROS 2 node sends its `ai_source` parameter, the demo sends `fake_ai`.
3. A record is written with one `write_all` and flushed before the reply leaves the bridge. If that fails, the host gets an `error` in place of the reply, the controller is closed and the bridge exits with code 3. If the log cannot be opened, or `audit_start` cannot be written, the bridge exits with code 3 before its `ready` line. So with `--audit-log`, no command leaves the bridge without its record. The round has already run when the write fails, but its commands are never sent, and the Python host publishes nothing once the bridge has stopped (invariant 7). Without `--audit-log` nothing changes.
4. `prev` is the SHA-256 (hex) of the previous record's line; `audit_start` has `null`. It shows whether a line of a session was edited, removed or reordered. Whoever can write the file can still rewrite a whole chain, so it is no signature. SHA-256 is written out in `src/audit.rs` (FIPS 180-4, checked against the standard test vectors) because the bridge, like the core crate, is std only.
5. `hun-ros2-bridge --replay <program.hun> <log.jsonl>` checks every session's chain and `seq`, opens a controller from the logged seeds, runs every logged step and reports each step whose verdict, per-joint outcome kind (with `from_ai`) or commands differ. Reason texts are printed but not compared, since they carry line numbers that move when the program is edited. Exit 0 when every step matches, 1 when some differ, 2 when the log is damaged or the program does not pass the gate. When the program declares `min_period:` (D67), the replay waits until each step's logged time since `open`; a step logged within about a millisecond of `min_period` can still come out differently.
6. The `hold: zero` missing-sensor line names what was zeroed and what was kept: `HOLD(zero) (missing sensor) zeroed wrist; kept shoulder (ratelimits, D39)`. A robot without rate-limited joints logs the same text as before. The interpreter and the transpiled binary write the same line (M5 corpus: `examples/hold_zero_ratelimited.hun`).
7. `hun_interp::VERSION` names the engine version in `audit_start`.
Options considered: (a) the log in the core crate, behind `SafetyController`, so typed-API and C ABI hosts get it too. Deferred: it adds file I/O and a failure mode to the core, and ROADMAP row 2 asked for the bridge first; typed-API and C ABI hosts can write the same records from `StepReport` (KNOWN_ISSUES). (b) Keep sending the reply when the log write fails, and report the failure. Rejected: an unlogged command is exactly what an audit log has to rule out, and AGENTS.md invariant 7 says unclear states fail closed. (c) On by default. Rejected: it writes about 0.8 KB per step (about 3.3 GB a day at 50 Hz) to a path the bridge would have to choose. (d) A replay that compares whole replies. Rejected: `overruns_total` depends on the machine's timing and reason texts change with line numbers, so every replay against an edited program would differ.
Compatibility: no valid request changes meaning. A `step` line with a third `;` field used to be an error; with a valid label it is now accepted. With `--audit-log`, the bridge stops on a failed write, so a full disk stops the robot's commands.
Overhead (4-vCPU Linux container, release build, `python3 integrations/ros2/python/bench_audit_log.py`, 20,000 closed-loop steps from Python, 3 runs): p50 per step 93.8 to 94.6 µs without the log and 103.2 to 105.3 µs with it, so 9 to 12 µs more; p99 154 to 193 µs without and 197 to 213 µs with; 769 bytes of log per step. The core crate's paths do not change: `cargo bench --bench hun_bench -- --quick` gives `session_step/arm3_sensor` p50 40.1 µs on `main` and 40.6 µs on this branch, within run-to-run noise.
Tests (red before the change): bridge `tests/audit_log.rs` (17 tests: SHA-256 vectors, record contents and exact replies, chain, bit-exact inputs, bad source labels, a failed write aborts with no commands, the log changes no reply, replay with no difference, with a changed policy, with an edited, missing or cut line, with a program that fails the gate, paced and unpaced `min_period` replay, and the binary's `--audit-log`, `--replay`, exit codes 3 and 64), `src/json.rs` unit tests, `tests/hold_zero_log_text.rs`, and `integrations/ros2/tests/test_audit_log.py` (demo and stub node logs replay with no difference; a narrower j2 limit gives differing steps). The paced `min_period` replay test was written after the replay code and passed on its first run; it is a check, not a red-green test.
Number: D70 is the inline-mode draft (PR #85) and PR #94 may add an entry for its `min_period` change, so this is D74; renumber on merge if needed.
